use crate::audit::{self, Actor, AuditRecord, Category};
use crate::database;
use crate::database::anonymous as anonymous_db;
use crate::database::anonymous::{AnonymousMessage, AnonymousSession};
use crate::database::config::Config;
use crate::error::ServerError;
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serenity::all::{ChannelId, CreateAttachment, CreateMessage, Http, MessageId};
use sha2::Sha256;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use zeroize::{Zeroize, Zeroizing};

const HASH_DOMAIN: &[u8] = b"anonymous-author-v1";

/// What the escrow map remembers about an author. It never reaches SQLite;
/// the only durable copy is the JSON dump posted to the private record channel
/// during a graceful shutdown.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EscrowedAuthor {
    pub uid: u64,
    pub handle: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionState {
    Active,
    Draining,
    Done,
}

struct SessionInner {
    key: Zeroizing<[u8; 32]>,
    authors: HashMap<String, EscrowedAuthor>,
    state: SessionState,
}

struct Session {
    id: String,
    started_at: DateTime<Utc>,
    inner: Mutex<SessionInner>,
}

static SESSION: OnceLock<Session> = OnceLock::new();

/// Parsed hash -> author maps for sessions that were already dumped. Cached
/// per process so repeated reveals of old messages do not refetch the file.
static OLD_DUMPS: LazyLock<Mutex<HashMap<String, HashMap<String, EscrowedAuthor>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug, Serialize, Deserialize)]
struct SessionDump {
    #[serde(default)]
    schema: u32,
    session_id: String,
    started_at: String,
    ended_at: String,
    authors: HashMap<String, EscrowedAuthor>,
}

fn session() -> Result<&'static Session, ServerError> {
    SESSION
        .get()
        .ok_or_else(|| ServerError::Internal("anonymous session is not initialized".into()))
}

fn lock_error() -> ServerError {
    ServerError::Internal("anonymous session lock is poisoned".into())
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

/// Start a fresh in-memory session. Any `active` row left behind belongs to a
/// process that died without a graceful shutdown, so it can never be revealed.
pub async fn init() -> Result<(), ServerError> {
    if SESSION.get().is_some() {
        return Ok(());
    }

    let now = Utc::now();
    let orphans =
        tokio::task::spawn_blocking(move || -> Result<Vec<AnonymousSession>, ServerError> {
            let mut connection = database::get_connection()?;
            let transaction = connection.transaction()?;
            let orphans = anonymous_db::orphan_active_sessions(&transaction, now)?;
            transaction.commit()?;
            Ok(orphans)
        })
        .await
        .map_err(|err| ServerError::Internal(format!("anonymous init join error: {err}")))??;

    for orphan in &orphans {
        audit::record(
            AuditRecord::new(
                Category::Anonymous,
                Actor::system("anonymous"),
                "anonymous.session.lost",
            )
            .target("anonymous_session", &orphan.id)
            .extra(serde_json::json!({ "author_count": orphan.author_count }))
            .source("system:/anonymous/startup"),
        );
    }

    let mut key = Zeroizing::new([0u8; 32]);
    rand::thread_rng().fill_bytes(&mut *key);
    let session = Session {
        id: uuid::Uuid::new_v4().to_string(),
        started_at: Utc::now(),
        inner: Mutex::new(SessionInner {
            key,
            authors: HashMap::new(),
            state: SessionState::Active,
        }),
    };
    let _ = SESSION.set(session);
    Ok(())
}

/// Hash an author and remember the mapping for the lifetime of this process.
pub fn escrow(uid: u64, handle: String, display_name: String) -> Result<String, ServerError> {
    let session = session()?;
    let mut inner = session.inner.lock().map_err(|_| lock_error())?;
    if inner.state != SessionState::Active {
        return Err(ServerError::Internal(
            "anonymous session is shutting down".into(),
        ));
    }
    let hash = hash_with_key(&inner.key[..], uid);
    inner.authors.insert(
        hash.clone(),
        EscrowedAuthor {
            uid,
            handle,
            display_name,
        },
    );
    Ok(hash)
}

/// Roll back a mapping when the post failed and the message was not stored.
pub fn forget(hash: &str) {
    if let Some(session) = SESSION.get() {
        if let Ok(mut inner) = session.inner.lock() {
            inner.authors.remove(hash);
        }
    }
}

/// Resolve a message's author through the current in-memory map, or through
/// the JSON dump of an earlier session.
pub async fn resolve_author(
    http: &Http,
    hash: &str,
    session_id: &str,
) -> Result<EscrowedAuthor, ServerError> {
    let session = session()?;
    if session_id == session.id {
        let inner = session.inner.lock().map_err(|_| lock_error())?;
        return inner
            .authors
            .get(hash)
            .cloned()
            .ok_or_else(|| ServerError::Internal("本工作階段的作者對照表找不到此雜湊".into()));
    }

    let authors = load_old_dump(http, session_id).await?;
    authors
        .get(hash)
        .cloned()
        .ok_or_else(|| ServerError::Internal("作者對照表找不到此雜湊".into()))
}

async fn load_old_dump(
    http: &Http,
    session_id: &str,
) -> Result<HashMap<String, EscrowedAuthor>, ServerError> {
    if let Some(cached) = OLD_DUMPS
        .lock()
        .map_err(|_| ServerError::Internal("anonymous dump cache lock is poisoned".into()))?
        .get(session_id)
        .cloned()
    {
        return Ok(cached);
    }

    let wanted = session_id.to_string();
    let record = tokio::task::spawn_blocking(move || -> Result<AnonymousSession, ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        let session = anonymous_db::session_by_id(&transaction, &wanted)?
            .ok_or_else(|| ServerError::Internal("找不到匿名工作階段".into()))?;
        transaction.commit()?;
        Ok(session)
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous dump lookup join error: {err}")))??;

    if record.status != "dumped" {
        return Err(ServerError::Internal(
            "此匿名工作階段的金鑰已遺失，無法揭露作者".into(),
        ));
    }

    let channel_id = record
        .record_channel_id
        .ok_or_else(|| ServerError::Internal("對照表沒有記錄頻道".into()))?;
    let message_id = record
        .dump_message_id
        .ok_or_else(|| ServerError::Internal("對照表沒有訊息 ID".into()))?;

    let message = ChannelId::new(channel_id as u64)
        .message(http, MessageId::new(message_id as u64))
        .await?;
    let attachment = message
        .attachments
        .first()
        .ok_or_else(|| ServerError::Internal("對照表訊息沒有附件".into()))?;
    let bytes = attachment.download().await?;
    let dump: SessionDump = serde_json::from_slice(&bytes)?;

    if dump.session_id != session_id {
        return Err(ServerError::Internal("對照表的 session ID 不符".into()));
    }

    OLD_DUMPS
        .lock()
        .map_err(|_| ServerError::Internal("anonymous dump cache lock is poisoned".into()))?
        .insert(session_id.to_string(), dump.authors.clone());
    Ok(dump.authors)
}

/// On a graceful shutdown, post this session's hash -> author map as a JSON
/// attachment to the private record channel, then zeroize the key.
pub async fn shutdown(http: Option<Arc<Http>>) -> Result<(), ServerError> {
    let Some(session) = SESSION.get() else {
        return Ok(());
    };

    let authors = {
        let mut inner = session.inner.lock().map_err(|_| lock_error())?;
        if inner.state != SessionState::Active {
            return Ok(());
        }
        inner.state = SessionState::Draining;
        inner.authors.clone()
    };

    if authors.is_empty() {
        finish_session(session);
        return Ok(());
    }

    let ended_at = Utc::now();
    let result = dump_and_mark(session, &authors, ended_at, http).await;
    finish_session(session);
    result
}

fn finish_session(session: &Session) {
    if let Ok(mut inner) = session.inner.lock() {
        (*inner.key).zeroize();
        inner.authors.clear();
        inner.state = SessionState::Done;
    }
}

async fn dump_and_mark(
    session: &Session,
    authors: &HashMap<String, EscrowedAuthor>,
    ended_at: DateTime<Utc>,
    http: Option<Arc<Http>>,
) -> Result<(), ServerError> {
    let Some(http) = http else {
        mark_lost(session, ended_at).await?;
        return Err(ServerError::Internal(
            "Discord HTTP client is unavailable; anonymous session marked lost".into(),
        ));
    };

    let channel = match record_channel_id().await {
        Ok(channel) => channel,
        Err(err) => {
            mark_lost(session, ended_at).await?;
            return Err(err);
        }
    };

    let dump = SessionDump {
        schema: 1,
        session_id: session.id.clone(),
        started_at: session.started_at.to_rfc3339(),
        ended_at: ended_at.to_rfc3339(),
        authors: authors.clone(),
    };
    let json = serde_json::to_vec_pretty(&dump)?;
    let filename = format!("anonymous-session-{}.json", session.id);

    let message = match ChannelId::new(channel)
        .send_message(
            &http,
            CreateMessage::new()
                .content(format!(
                    "匿名工作階段 `{}` 已結束，共 {} 位作者。對照表見附件。",
                    session.id,
                    authors.len()
                ))
                .add_file(CreateAttachment::bytes(json, filename)),
        )
        .await
    {
        Ok(message) => message,
        Err(err) => {
            mark_lost(session, ended_at).await?;
            return Err(err.into());
        }
    };

    let dump_message_id = message.id.get() as i64;
    let author_count = authors.len() as i64;
    let session_id = session.id.clone();
    let ended_at_copy = ended_at;
    let stored = tokio::task::spawn_blocking(move || -> Result<(), ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        anonymous_db::mark_session_dumped(
            &transaction,
            &session_id,
            ended_at_copy,
            channel as i64,
            dump_message_id,
            author_count,
        )?;
        transaction.commit()?;
        Ok(())
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous dump join error: {err}")))?;

    match stored {
        Ok(()) => {
            audit::record(
                AuditRecord::new(
                    Category::Anonymous,
                    Actor::system("anonymous"),
                    "anonymous.session.dump",
                )
                .target("anonymous_session", &session.id)
                .extra(serde_json::json!({
                    "author_count": authors.len(),
                    "dump_message_id": dump_message_id,
                    "record_channel_id": channel,
                }))
                .source("system:/anonymous/shutdown"),
            );
            Ok(())
        }
        Err(err) => {
            log::error!("failed to persist anonymous session dump metadata: {err}");
            Err(err)
        }
    }
}

async fn mark_lost(session: &Session, ended_at: DateTime<Utc>) -> Result<(), ServerError> {
    let session_id = session.id.clone();
    tokio::task::spawn_blocking(move || -> Result<(), ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        anonymous_db::mark_session_lost(&transaction, &session_id, ended_at)?;
        transaction.commit()?;
        Ok(())
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous lost-state join error: {err}")))??;

    audit::record(
        AuditRecord::new(
            Category::Anonymous,
            Actor::system("anonymous"),
            "anonymous.session.lost",
        )
        .target("anonymous_session", &session.id)
        .source("system:/anonymous/shutdown"),
    );
    Ok(())
}

pub async fn record_channel_id() -> Result<u64, ServerError> {
    let value = tokio::task::spawn_blocking(|| -> Result<Option<String>, ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        let value = Config::ChannelAnonymousRecord.get(&transaction)?;
        transaction.commit()?;
        Ok(value)
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous config join error: {err}")))??;

    value
        .and_then(|value| value.trim().parse::<u64>().ok())
        .ok_or_else(|| ServerError::Internal("匿名記錄頻道尚未設定".into()))
}

/// Insert a row for this message. The caller supplies everything except the
/// anonymous number, which is returned.
pub fn new_message(
    session_id: &str,
    author_hash: String,
    content: String,
    image_url: Option<String>,
    guild_id: i64,
    public_channel_id: i64,
    record_channel_id: i64,
) -> AnonymousMessage {
    AnonymousMessage {
        id: 0,
        session_id: session_id.to_string(),
        author_hash,
        content,
        image_url,
        guild_id,
        public_channel_id,
        public_message_id: None,
        record_channel_id: Some(record_channel_id),
        record_message_id: None,
        created_at: Utc::now(),
        revealed_at: None,
        revealed_by: None,
    }
}

/// Read the current session ID, used when constructing a message row.
pub fn session_id() -> Result<&'static str, ServerError> {
    let session = session()?;
    Ok(&session.id)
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
    fn dump_roundtrips() {
        let mut authors = HashMap::new();
        authors.insert(
            "abc".to_string(),
            EscrowedAuthor {
                uid: 42,
                handle: "oreki".to_string(),
                display_name: "惡靈".to_string(),
            },
        );
        let dump = SessionDump {
            schema: 1,
            session_id: "session".to_string(),
            started_at: "2026-01-01T00:00:00Z".to_string(),
            ended_at: "2026-01-02T00:00:00Z".to_string(),
            authors,
        };
        let bytes = serde_json::to_vec(&dump).unwrap();
        let parsed: SessionDump = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(parsed.authors.get("abc").unwrap().uid, 42);
        assert_eq!(parsed.authors.len(), 1);
    }
}
