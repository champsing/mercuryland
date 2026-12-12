use crate::audit::{self, Actor, AuditRecord, Category};
use crate::config::CONFIG;
use crate::database;
use crate::database::anonymous as anonymous_db;
use crate::database::anonymous::AnonymousMessage;
use crate::database::config::Config;
use crate::error::ServerError;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use chrono::Utc;
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serenity::all::{ChannelId, CreateAllowedMentions, CreateAttachment, CreateMessage, Http};
use sha2::Sha256;
use std::fmt::Write as _;
use std::io::{Read, Write as IoWrite};
use std::sync::OnceLock;
use std::time::Duration;
use zeroize::Zeroizing;

const ENVELOPE_SCHEMA: u32 = 1;
const PAYLOAD_SCHEMA: u32 = 1;
const HASH_DOMAIN: &[u8] = b"anonymous-author-v1";

/// The plaintext carried inside the age ciphertext. The ids bind the
/// ciphertext to one public message so a stored envelope cannot be replayed
/// against another message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedPayload {
    pub schema: u32,
    pub anonymous_id: i64,
    pub uid: u64,
    /// Captured at submission so the guardian can still render a name if the
    /// account has left the guild by reveal time.
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub display_name: String,
}

/// The JSON attachment A posts to the guardian's private envelope channel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope {
    pub schema: u32,
    pub anonymous_id: i64,
    pub public_message_id: i64,
    pub guild_id: i64,
    pub public_channel_id: i64,
    pub content: String,
    pub image_url: Option<String>,
    pub author_hash: String,
    /// Base64 of the age ciphertext.
    pub ciphertext: String,
    pub created_at: String,
}

/// Per-process HMAC key for the pseudonymous author hash shown in the record
/// log. It is unrelated to the guardian's decryption key and is never
/// persisted, so the hash changes across process restarts.
static HASH_KEY: OnceLock<Zeroizing<[u8; 32]>> = OnceLock::new();
/// The guardian's public key, pinned through `data/config.json`.
static GUARDIAN_PUBKEY: OnceLock<String> = OnceLock::new();

/// Load the guardian public key, generate the hash key, and recover any
/// envelope that was mid-send when the process last stopped.
#[allow(deprecated)]
pub async fn init() -> Result<(), ServerError> {
    if HASH_KEY.get().is_none() {
        let mut key = Zeroizing::new([0u8; 32]);
        rand::thread_rng().fill_bytes(&mut *key);
        let _ = HASH_KEY.set(key);
    }

    match CONFIG
        .discord
        .anonymous_guardian_pubkey
        .as_deref()
        .map(str::trim)
    {
        Some(pubkey) if !pubkey.is_empty() => match pubkey.parse::<age::x25519::Recipient>() {
            Ok(_) => {
                log::info!("anonymous: guardian public key {pubkey}");
                let _ = GUARDIAN_PUBKEY.set(pubkey.to_string());
            }
            Err(err) => log::error!("anonymous: invalid guardian public key: {err}"),
        },
        _ => log::warn!(
            "anonymous: discord.anonymous_guardian_pubkey is not set; anonymous posting is disabled"
        ),
    }

    // A crash between claiming and sending leaves rows in `sending`.
    let reset = tokio::task::spawn_blocking(|| -> Result<(), ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        anonymous_db::reset_sending(&transaction)?;
        transaction.commit()?;
        Ok(())
    })
    .await;
    match reset {
        Ok(Ok(())) => {}
        Ok(Err(err)) => log::error!("anonymous: failed to reset sending envelopes: {err}"),
        Err(err) => log::error!("anonymous: reset join error: {err}"),
    }

    Ok(())
}

fn hash_with_key(key: &[u8], uid: u64) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(HASH_DOMAIN);
    mac.update(&uid.to_le_bytes());
    let digest = mac.finalize().into_bytes();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Pseudonymous hash for the record log. It is intentionally not reversible.
pub fn hash_author(uid: u64) -> Result<String, ServerError> {
    let key = HASH_KEY
        .get()
        .ok_or_else(|| ServerError::Internal("anonymous hash key is not initialized".into()))?;
    Ok(hash_with_key(&key[..], uid))
}

pub fn guardian_pubkey() -> Result<&'static str, ServerError> {
    GUARDIAN_PUBKEY
        .get()
        .map(|pubkey| pubkey.as_str())
        .ok_or_else(|| ServerError::Internal("匿名 guardian 公鑰尚未設定".into()))
}

/// Encrypt one author UID to the guardian's public key.
pub fn encrypt_uid(
    uid: u64,
    anonymous_id: i64,
    handle: &str,
    display_name: &str,
) -> Result<Vec<u8>, ServerError> {
    encrypt_uid_with(guardian_pubkey()?, uid, anonymous_id, handle, display_name)
}

/// Same as [`encrypt_uid`] but with an explicit recipient, for tests and
/// setup helpers.
#[allow(deprecated)]
pub fn encrypt_uid_with(
    pubkey: &str,
    uid: u64,
    anonymous_id: i64,
    handle: &str,
    display_name: &str,
) -> Result<Vec<u8>, ServerError> {
    let recipient = pubkey
        .parse::<age::x25519::Recipient>()
        .map_err(|err| ServerError::Internal(format!("invalid guardian public key: {err}")))?;
    let payload = EncryptedPayload {
        schema: PAYLOAD_SCHEMA,
        anonymous_id,
        uid,
        handle: handle.to_string(),
        display_name: display_name.to_string(),
    };
    let plaintext = serde_json::to_vec(&payload)?;

    let encryptor =
        age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
            .map_err(|err| ServerError::Internal(format!("age encryptor: {err}")))?;
    let mut ciphertext = Vec::new();
    let mut writer = encryptor
        .wrap_output(&mut ciphertext)
        .map_err(|err| ServerError::Internal(format!("age wrap output: {err}")))?;
    writer.write_all(&plaintext)?;
    writer.finish()?;
    Ok(ciphertext)
}

/// Decrypt an envelope. Only the guardian has the matching identity.
pub fn decrypt_uid(
    identity: &age::x25519::Identity,
    ciphertext: &[u8],
) -> Result<EncryptedPayload, ServerError> {
    let decryptor = age::Decryptor::new(ciphertext)
        .map_err(|err| ServerError::Internal(format!("age decryptor: {err}")))?;
    let mut reader = decryptor
        .decrypt(std::iter::once(identity as &dyn age::Identity))
        .map_err(|err| ServerError::Internal(format!("age decrypt: {err}")))?;
    let mut plaintext = Vec::new();
    reader.read_to_end(&mut plaintext)?;
    let payload: EncryptedPayload = serde_json::from_slice(&plaintext)?;
    Ok(payload)
}

pub fn encode_ciphertext(ciphertext: &[u8]) -> String {
    BASE64.encode(ciphertext)
}

pub fn decode_ciphertext(encoded: &str) -> Result<Vec<u8>, ServerError> {
    BASE64
        .decode(encoded.trim())
        .map_err(|err| ServerError::Internal(format!("invalid envelope ciphertext: {err}")))
}

/// The private channel where A posts envelopes for the guardian.
pub async fn envelope_channel_id() -> Result<u64, ServerError> {
    let value = tokio::task::spawn_blocking(|| -> Result<Option<String>, ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        let value = Config::ChannelAnonymousEnvelope.get(&transaction)?;
        transaction.commit()?;
        Ok(value)
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous config join error: {err}")))??;

    value
        .and_then(|value| value.trim().parse::<u64>().ok())
        .ok_or_else(|| ServerError::Internal("匿名信封頻道尚未設定".into()))
}

async fn send_envelope(http: &Http, message: &AnonymousMessage) -> Result<i64, ServerError> {
    let channel = envelope_channel_id().await?;
    let public_message_id = message
        .public_message_id
        .ok_or_else(|| ServerError::Internal("匿名訊息尚未發佈".into()))?;
    let ciphertext = message
        .guardian_ciphertext
        .as_deref()
        .ok_or_else(|| ServerError::Internal("匿名訊息缺少 guardian 密文".into()))?;

    let envelope = Envelope {
        schema: ENVELOPE_SCHEMA,
        anonymous_id: message.id,
        public_message_id,
        guild_id: message.guild_id,
        public_channel_id: message.public_channel_id,
        content: message.content.clone(),
        image_url: message.image_url.clone(),
        author_hash: message.author_hash.clone(),
        ciphertext: encode_ciphertext(ciphertext),
        created_at: message.created_at.to_rfc3339(),
    };
    let json = serde_json::to_vec_pretty(&envelope)?;
    let filename = format!("anonymous-envelope-{}.json", message.id);

    let sent = ChannelId::new(channel)
        .send_message(
            http,
            CreateMessage::new()
                .content(format!("匿名信封 #{}", message.id))
                .add_file(CreateAttachment::bytes(json, filename))
                .allowed_mentions(CreateAllowedMentions::default()),
        )
        .await?;
    Ok(sent.id.get() as i64)
}

/// Claim one pending envelope and send it. Safe to call from the modal and
/// from the retry loop concurrently: only the claim winner sends.
pub async fn dispatch(http: &Http, id: i64) -> Result<(), ServerError> {
    if !claim(id).await? {
        return Ok(());
    }
    let Some(message) = load(id).await? else {
        return Ok(());
    };
    if message.public_message_id.is_none() || message.guardian_ciphertext.is_none() {
        mark_pending(id).await?;
        return Ok(());
    }

    match send_envelope(http, &message).await {
        Ok(envelope_id) => {
            mark_sent(id, envelope_id).await?;
            audit::record(
                AuditRecord::new(
                    Category::Anonymous,
                    Actor::system("anonymous"),
                    "anonymous.envelope.sent",
                )
                .target("anonymous_message", id)
                .extra(serde_json::json!({ "envelope_message_id": envelope_id }))
                .source("discord:/anonymous"),
            );
            Ok(())
        }
        Err(err) => {
            mark_pending(id).await?;
            audit::record(
                AuditRecord::new(
                    Category::Anonymous,
                    Actor::system("anonymous"),
                    "anonymous.envelope.failed",
                )
                .target("anonymous_message", id)
                .extra(serde_json::json!({ "error": err.to_string() }))
                .source("discord:/anonymous"),
            );
            Err(err)
        }
    }
}

/// Periodically retry envelopes that could not be sent at submission time.
pub async fn retry_loop() {
    loop {
        let Some(http) = crate::discord::http() else {
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        };
        let ids = match pending_ids().await {
            Ok(ids) => ids,
            Err(err) => {
                log::error!("anonymous retry: failed to list pending envelopes: {err}");
                tokio::time::sleep(Duration::from_secs(60)).await;
                continue;
            }
        };
        for id in ids {
            if let Err(err) = dispatch(&http, id).await {
                log::error!("anonymous envelope dispatch failed for #{id}: {err}");
            }
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

async fn claim(id: i64) -> Result<bool, ServerError> {
    tokio::task::spawn_blocking(move || -> Result<bool, ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        let claimed = anonymous_db::claim_pending(&transaction, id, Utc::now())?;
        transaction.commit()?;
        Ok(claimed)
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous claim join error: {err}")))?
}

async fn load(id: i64) -> Result<Option<AnonymousMessage>, ServerError> {
    tokio::task::spawn_blocking(move || -> Result<Option<AnonymousMessage>, ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        let message = anonymous_db::by_id(&transaction, id)?;
        transaction.commit()?;
        Ok(message)
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous load join error: {err}")))?
}

async fn mark_sent(id: i64, envelope_id: i64) -> Result<(), ServerError> {
    tokio::task::spawn_blocking(move || -> Result<(), ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        anonymous_db::mark_sent(&transaction, id, envelope_id, Utc::now())?;
        transaction.commit()?;
        Ok(())
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous mark-sent join error: {err}")))?
}

async fn mark_pending(id: i64) -> Result<(), ServerError> {
    tokio::task::spawn_blocking(move || -> Result<(), ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        anonymous_db::mark_pending(&transaction, id)?;
        transaction.commit()?;
        Ok(())
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous mark-pending join error: {err}")))?
}

async fn pending_ids() -> Result<Vec<i64>, ServerError> {
    tokio::task::spawn_blocking(|| -> Result<Vec<i64>, ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        let ids = anonymous_db::pending_ids(&transaction)?;
        transaction.commit()?;
        Ok(ids)
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous pending join error: {err}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_is_deterministic_and_keyed() {
        let first = hash_with_key(b"key-one", 123);
        let second = hash_with_key(b"key-one", 123);
        let other_key = hash_with_key(b"key-two", 123);
        let other_uid = hash_with_key(b"key-one", 124);

        assert_eq!(first, second);
        assert_ne!(first, other_key);
        assert_ne!(first, other_uid);
        assert_eq!(first.len(), 64);
    }

    #[test]
    fn age_roundtrip_binds_the_anonymous_id() {
        #[allow(deprecated)]
        let identity = age::x25519::Identity::generate();
        let public = identity.to_public().to_string();
        let ciphertext = encrypt_uid_with(&public, 42, 7, "oreki", "惡靈").expect("encrypt");
        let payload = decrypt_uid(&identity, &ciphertext).expect("decrypt");
        assert_eq!(payload.schema, PAYLOAD_SCHEMA);
        assert_eq!(payload.anonymous_id, 7);
        assert_eq!(payload.uid, 42);
        assert_eq!(payload.handle, "oreki");
        assert_eq!(payload.display_name, "惡靈");
    }

    #[test]
    fn envelope_roundtrips() {
        let envelope = Envelope {
            schema: ENVELOPE_SCHEMA,
            anonymous_id: 7,
            public_message_id: 100,
            guild_id: 1,
            public_channel_id: 2,
            content: "hello".into(),
            image_url: None,
            author_hash: "hash".into(),
            ciphertext: encode_ciphertext(b"ciphertext"),
            created_at: "2026-01-01T00:00:00Z".into(),
        };
        let json = serde_json::to_vec(&envelope).unwrap();
        let parsed: Envelope = serde_json::from_slice(&json).unwrap();
        assert_eq!(parsed.anonymous_id, 7);
        assert_eq!(
            decode_ciphertext(&parsed.ciphertext).unwrap(),
            b"ciphertext"
        );
    }
}
