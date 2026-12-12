use crate::anonymous::{Envelope, decode_ciphertext, decrypt_uid};
use crate::audit::{self, Actor, AuditRecord, Category};
use crate::error::ServerError;
use age::secrecy::ExposeSecret;
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Deserialize;
use serenity::all::*;
use std::fs;
use std::sync::Mutex;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS guardian_message (
    anonymous_id INTEGER PRIMARY KEY,
    public_message_id INTEGER NOT NULL UNIQUE,
    guild_id INTEGER NOT NULL,
    public_channel_id INTEGER NOT NULL,
    content TEXT NOT NULL,
    image_url TEXT,
    author_hash TEXT NOT NULL,
    ciphertext BLOB NOT NULL,
    envelope_message_id INTEGER NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    record_log_message_id INTEGER,
    revealed_at TEXT,
    revealed_by INTEGER
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_guardian_public
    ON guardian_message(public_message_id);
CREATE UNIQUE INDEX IF NOT EXISTS idx_guardian_envelope
    ON guardian_message(envelope_message_id);
";

/// Secret-free configuration, read from `data/guardian.json` on the guardian
/// host. The private key lives in `data/guardian.key` (or the env override).
#[derive(Deserialize)]
pub struct GuardianConfig {
    #[serde(default)]
    pub token: String,
    pub envelope_channel: u64,
    pub record_channel: u64,
    pub revealer: u64,
    pub a_bot_id: u64,
    #[serde(default)]
    pub guild_id: Option<u64>,
    #[serde(default = "default_database")]
    pub database: String,
    #[serde(default = "default_identity_file")]
    pub identity_file: String,
}

fn default_database() -> String {
    "data/guardian.db".to_string()
}

fn default_identity_file() -> String {
    "data/guardian.key".to_string()
}

struct GuardianRow {
    anonymous_id: i64,
    public_message_id: i64,
    guild_id: i64,
    public_channel_id: i64,
    content: String,
    image_url: Option<String>,
    author_hash: String,
    ciphertext: Vec<u8>,
    created_at: String,
    record_log_message_id: Option<i64>,
    revealed_at: Option<String>,
}

impl TryFrom<&Row<'_>> for GuardianRow {
    type Error = rusqlite::Error;

    fn try_from(value: &Row<'_>) -> Result<Self, Self::Error> {
        Ok(Self {
            anonymous_id: value.get("anonymous_id")?,
            public_message_id: value.get("public_message_id")?,
            guild_id: value.get("guild_id")?,
            public_channel_id: value.get("public_channel_id")?,
            content: value.get("content")?,
            image_url: value.get("image_url")?,
            author_hash: value.get("author_hash")?,
            ciphertext: value.get("ciphertext")?,
            created_at: value.get("created_at")?,
            record_log_message_id: value.get("record_log_message_id")?,
            revealed_at: value.get("revealed_at")?,
        })
    }
}

/// Entry point for the `anonymous_guardian` binary.
pub async fn run() -> Result<(), ServerError> {
    let mut args = std::env::args().skip(1);
    if let Some(command) = args.next() {
        return match command.as_str() {
            "keygen" => keygen(),
            other => Err(ServerError::Internal(format!(
                "unknown guardian command: {other}"
            ))),
        };
    }

    audit::init();
    tokio::spawn(audit::prune_loop());

    let config = load_config()?;
    let identity = load_identity(&config)?;
    let database = open_db(&config.database)?;
    let token = config.token.clone();
    let handler = Handler {
        config,
        identity,
        db: Mutex::new(database),
        process_lock: tokio::sync::Mutex::new(()),
    };

    let mut client = ClientBuilder::new(
        token,
        GatewayIntents::non_privileged() | GatewayIntents::MESSAGE_CONTENT,
    )
    .event_handler(handler)
    .await?;

    tokio::select! {
        result = client.start() => {
            result?;
        }
        _ = shutdown_signal() => {
            client.shard_manager.shutdown_all().await;
        }
    }
    Ok(())
}

fn keygen() -> Result<(), ServerError> {
    fs::create_dir_all("data")?;
    let path = std::path::Path::new("data/guardian.key");
    if path.exists() {
        let secret = fs::read_to_string(path)?.trim().to_string();
        let identity = secret
            .parse::<age::x25519::Identity>()
            .map_err(|err| ServerError::Internal(format!("invalid guardian key: {err}")))?;
        println!("guardian key already exists: {}", path.display());
        println!("public key: {}", identity.to_public());
        return Ok(());
    }

    #[allow(deprecated)]
    let identity = age::x25519::Identity::generate();
    let secret = identity.to_string();
    fs::write(path, secret.expose_secret().as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }

    println!("guardian private key saved to {}", path.display());
    println!("Copy this public key into the Mercury host's data/config.json:");
    println!(
        "\"anonymous_guardian_pubkey\": \"{}\"",
        identity.to_public()
    );
    Ok(())
}

fn load_config() -> Result<GuardianConfig, ServerError> {
    let raw = fs::read_to_string("data/guardian.json")
        .map_err(|err| ServerError::Internal(format!("cannot read data/guardian.json: {err}")))?;
    let mut config: GuardianConfig = serde_json::from_str(&raw)?;

    if config.token.trim().is_empty() {
        config.token = std::env::var("ANONYMOUS_GUARDIAN_TOKEN").map_err(|_| {
            ServerError::Internal(
                "guardian token is missing; set it in data/guardian.json or ANONYMOUS_GUARDIAN_TOKEN"
                    .into(),
            )
        })?;
    }
    if config.envelope_channel == 0
        || config.record_channel == 0
        || config.revealer == 0
        || config.a_bot_id == 0
    {
        return Err(ServerError::Internal(
            "guardian config: channels, revealer, and a_bot_id must be non-zero".into(),
        ));
    }
    Ok(config)
}

fn load_identity(config: &GuardianConfig) -> Result<age::x25519::Identity, ServerError> {
    let secret = match std::env::var("ANONYMOUS_GUARDIAN_IDENTITY") {
        Ok(value) if !value.trim().is_empty() => value.trim().to_string(),
        _ => fs::read_to_string(&config.identity_file)
            .map_err(|err| {
                ServerError::Internal(format!(
                    "cannot read guardian identity {}; run `anonymous_guardian keygen`: {err}",
                    config.identity_file
                ))
            })?
            .trim()
            .to_string(),
    };
    secret
        .parse::<age::x25519::Identity>()
        .map_err(|err| ServerError::Internal(format!("invalid guardian identity: {err}")))
}

fn open_db(path: &str) -> Result<Connection, ServerError> {
    if let Some(parent) = std::path::Path::new(path).parent() {
        fs::create_dir_all(parent)?;
    }
    let connection = Connection::open(path)?;
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    connection.pragma_update(None, "journal_mode", &"WAL")?;
    connection.execute_batch(SCHEMA)?;
    Ok(connection)
}

fn insert_envelope(
    connection: &Connection,
    envelope_message_id: i64,
    envelope: &Envelope,
    ciphertext: &[u8],
) -> Result<bool, ServerError> {
    let affected = connection.execute(
        "INSERT OR IGNORE INTO guardian_message
            (anonymous_id, public_message_id, guild_id, public_channel_id, content,
             image_url, author_hash, ciphertext, envelope_message_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            envelope.anonymous_id,
            envelope.public_message_id,
            envelope.guild_id,
            envelope.public_channel_id,
            envelope.content,
            envelope.image_url,
            envelope.author_hash,
            ciphertext,
            envelope_message_id,
            envelope.created_at,
        ],
    )?;
    Ok(affected == 1)
}

fn log_message_id(connection: &Connection, anonymous_id: i64) -> Result<Option<i64>, ServerError> {
    let value = connection
        .query_row(
            "SELECT record_log_message_id FROM guardian_message WHERE anonymous_id = ?1",
            [anonymous_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(value.flatten())
}

fn set_log_message_id(
    connection: &Connection,
    anonymous_id: i64,
    message_id: i64,
) -> Result<(), ServerError> {
    connection.execute(
        "UPDATE guardian_message SET record_log_message_id = ?1 WHERE anonymous_id = ?2",
        params![message_id, anonymous_id],
    )?;
    Ok(())
}

fn row_by_public_message_id(
    connection: &Connection,
    public_message_id: i64,
) -> Result<Option<GuardianRow>, ServerError> {
    let row = connection
        .query_row(
            "SELECT anonymous_id, public_message_id, guild_id, public_channel_id, content,
                    image_url, author_hash, ciphertext, created_at, record_log_message_id,
                    revealed_at
               FROM guardian_message
              WHERE public_message_id = ?1",
            [public_message_id],
            |row| GuardianRow::try_from(row),
        )
        .optional()?;
    Ok(row)
}

fn mark_revealed(
    connection: &Connection,
    anonymous_id: i64,
    revealed_by: i64,
    revealed_at: DateTime<Utc>,
) -> Result<bool, ServerError> {
    let affected = connection.execute(
        "UPDATE guardian_message
            SET revealed_at = ?1, revealed_by = ?2
          WHERE anonymous_id = ?3 AND revealed_at IS NULL",
        params![revealed_at.to_rfc3339(), revealed_by, anonymous_id],
    )?;
    Ok(affected == 1)
}

fn unmark_revealed(connection: &Connection, anonymous_id: i64) -> Result<(), ServerError> {
    connection.execute(
        "UPDATE guardian_message
            SET revealed_at = NULL, revealed_by = NULL
          WHERE anonymous_id = ?1",
        [anonymous_id],
    )?;
    Ok(())
}

fn last_envelope_id(connection: &Connection) -> Result<i64, ServerError> {
    let id = connection.query_row(
        "SELECT COALESCE(MAX(envelope_message_id), 0) FROM guardian_message",
        [],
        |row| row.get(0),
    )?;
    Ok(id)
}

struct Handler {
    config: GuardianConfig,
    identity: age::x25519::Identity,
    db: Mutex<Connection>,
    /// Serializes envelope processing so the startup scan and live message
    /// events cannot both post the record log for the same envelope.
    process_lock: tokio::sync::Mutex<()>,
}

#[serenity::async_trait]
impl EventHandler for Handler {
    async fn ready(&self, ctx: Context, ready: Ready) {
        log::info!("guardian logged in as {}", ready.user.name);
        if let Err(err) = self.scan_envelopes(&ctx).await {
            log::error!("guardian envelope scan failed: {err}");
        }
    }

    async fn message(&self, ctx: Context, message: Message) {
        if message.channel_id.get() != self.config.envelope_channel {
            return;
        }
        if message.author.id.get() != self.config.a_bot_id {
            return;
        }
        if let Err(err) = self.process_envelope(&ctx, &message).await {
            log::error!("guardian envelope processing failed: {err}");
        }
    }

    async fn reaction_add(&self, ctx: Context, reaction: Reaction) {
        if let Err(err) = self.handle_reveal(&ctx, &reaction).await {
            log::error!("guardian reveal failed: {err}");
        }
    }
}

impl Handler {
    /// Recover envelopes that arrived while the guardian was offline.
    async fn scan_envelopes(&self, ctx: &Context) -> Result<(), ServerError> {
        let last = {
            let connection = self.lock_db()?;
            last_envelope_id(&connection)?
        };
        let channel = ChannelId::new(self.config.envelope_channel);
        let mut after = last;

        loop {
            let mut builder = GetMessages::new().limit(100);
            if after > 0 {
                builder = builder.after(MessageId::new(after as u64));
            }
            let mut page = channel.messages(&ctx.http, builder).await?;
            if page.is_empty() {
                break;
            }
            page.reverse();
            let newest = page
                .last()
                .map(|message| message.id.get() as i64)
                .unwrap_or(after);

            for message in &page {
                if message.author.id.get() == self.config.a_bot_id {
                    if let Err(err) = self.process_envelope(ctx, message).await {
                        log::error!("guardian envelope scan item {} failed: {err}", message.id);
                    }
                }
            }

            if after == 0 {
                // A fresh guardian only needs the most recent page.
                break;
            }
            after = newest;
            if page.len() < 100 {
                break;
            }
        }
        Ok(())
    }

    async fn process_envelope(&self, ctx: &Context, message: &Message) -> Result<(), ServerError> {
        let _guard = self.process_lock.lock().await;
        let attachment = message
            .attachments
            .first()
            .ok_or_else(|| ServerError::Internal("guardian envelope has no attachment".into()))?;
        let bytes = attachment.download().await?;
        let envelope: Envelope = serde_json::from_slice(&bytes)?;

        if envelope.schema != 1 {
            return Err(ServerError::Internal(
                "unsupported guardian envelope schema".into(),
            ));
        }
        if let Some(guild_id) = self.config.guild_id {
            if envelope.guild_id != guild_id as i64 {
                return Err(ServerError::Internal(
                    "guardian envelope guild mismatch".into(),
                ));
            }
        }

        let ciphertext = decode_ciphertext(&envelope.ciphertext)?;
        let envelope_message_id = message.id.get() as i64;
        let inserted = {
            let connection = self.lock_db()?;
            insert_envelope(&connection, envelope_message_id, &envelope, &ciphertext)?
        };

        let log_id = {
            let connection = self.lock_db()?;
            log_message_id(&connection, envelope.anonymous_id)?
        };
        if log_id.is_none() {
            let log = ChannelId::new(self.config.record_channel)
                .send_message(
                    &ctx.http,
                    CreateMessage::new()
                        .embed(record_log_embed(&envelope))
                        .allowed_mentions(CreateAllowedMentions::default()),
                )
                .await?;
            let connection = self.lock_db()?;
            set_log_message_id(&connection, envelope.anonymous_id, log.id.get() as i64)?;
        }

        if inserted {
            audit::record(
                AuditRecord::new(
                    Category::Anonymous,
                    Actor::system("guardian"),
                    "anonymous.envelope.received",
                )
                .target("anonymous_message", envelope.anonymous_id)
                .extra(serde_json::json!({
                    "envelope_message_id": envelope_message_id,
                    "author_hash": envelope.author_hash,
                }))
                .source("guardian:/envelope"),
            );
        }

        let _ = message
            .react(&ctx.http, ReactionType::Unicode("✅".into()))
            .await;
        Ok(())
    }

    async fn handle_reveal(&self, ctx: &Context, reaction: &Reaction) -> Result<(), ServerError> {
        let Some(user_id) = reaction.user_id else {
            return Ok(());
        };
        if !is_reveal_reaction(&reaction.emoji, user_id.get(), self.config.revealer) {
            return Ok(());
        }
        let Some(guild_id) = reaction.guild_id else {
            return Ok(());
        };

        let public_message_id = reaction.message_id.get() as i64;
        let row = {
            let connection = self.lock_db()?;
            row_by_public_message_id(&connection, public_message_id)?
        };
        let Some(row) = row else {
            return Ok(());
        };
        if row.revealed_at.is_some() {
            return Ok(());
        }

        let payload = match decrypt_uid(&self.identity, &row.ciphertext) {
            Ok(payload) => payload,
            Err(err) => {
                let _ = ChannelId::new(self.config.record_channel)
                    .send_message(
                        &ctx.http,
                        CreateMessage::new()
                            .content(format!("⚠️ 無法揭露匿名水星 #{}：{err}", row.anonymous_id))
                            .allowed_mentions(CreateAllowedMentions::default()),
                    )
                    .await;
                return Err(err);
            }
        };
        if payload.schema != 1 || payload.anonymous_id != row.anonymous_id {
            let err =
                ServerError::Internal("guardian payload does not match the stored message".into());
            let _ = ChannelId::new(self.config.record_channel)
                .send_message(
                    &ctx.http,
                    CreateMessage::new()
                        .content(format!("⚠️ 無法揭露匿名水星 #{}：{err}", row.anonymous_id))
                        .allowed_mentions(CreateAllowedMentions::default()),
                )
                .await;
            return Err(err);
        }

        let (display_name, handle, avatar) = profile(
            ctx,
            guild_id,
            payload.uid,
            &payload.display_name,
            &payload.handle,
        )
        .await;

        let claimed = {
            let connection = self.lock_db()?;
            mark_revealed(
                &connection,
                row.anonymous_id,
                user_id.get() as i64,
                Utc::now(),
            )?
        };
        if !claimed {
            return Ok(());
        }

        let mut message = CreateMessage::new()
            .embed(reveal_embed(
                &row,
                payload.uid,
                &display_name,
                &handle,
                avatar.as_deref(),
                user_id.get(),
            ))
            .allowed_mentions(CreateAllowedMentions::default());
        if let Some(log_id) = row.record_log_message_id {
            message = message.reference_message((
                ChannelId::new(self.config.record_channel),
                MessageId::new(log_id as u64),
            ));
        }

        match ChannelId::new(self.config.record_channel)
            .send_message(&ctx.http, message)
            .await
        {
            Ok(sent) => {
                audit::record(
                    AuditRecord::new(
                        Category::Anonymous,
                        Actor::discord(user_id.get()),
                        "anonymous.message.reveal",
                    )
                    .target("anonymous_message", row.anonymous_id)
                    .extra(serde_json::json!({
                        "author_uid": payload.uid,
                        "handle": handle,
                        "display_name": display_name,
                        "public_message_id": public_message_id,
                        "reveal_message_id": sent.id.get(),
                    }))
                    .source("guardian:/reveal"),
                );
                Ok(())
            }
            Err(err) => {
                let connection = self.lock_db()?;
                unmark_revealed(&connection, row.anonymous_id)?;
                log::error!(
                    "guardian reveal post failed for #{}: {err}",
                    row.anonymous_id
                );
                Err(err.into())
            }
        }
    }

    fn lock_db(&self) -> Result<std::sync::MutexGuard<'_, Connection>, ServerError> {
        self.db
            .lock()
            .map_err(|_| ServerError::Internal("guardian database lock is poisoned".into()))
    }
}

fn is_reveal_reaction(emoji: &ReactionType, user_id: u64, revealer: u64) -> bool {
    user_id == revealer && matches!(emoji, ReactionType::Unicode(value) if value == "💀")
}

async fn profile(
    ctx: &Context,
    guild_id: GuildId,
    uid: u64,
    fallback_display_name: &str,
    fallback_handle: &str,
) -> (String, String, Option<String>) {
    let user_id = UserId::new(uid);
    if let Ok(member) = ctx.http.get_member(guild_id, user_id).await {
        let avatar = member
            .avatar_url()
            .or_else(|| member.user.avatar_url())
            .or_else(|| Some(member.user.default_avatar_url()));
        return (
            member.display_name().to_string(),
            member.user.name.clone(),
            avatar,
        );
    }
    if let Ok(user) = ctx.http.get_user(user_id).await {
        let display_name = user
            .global_name
            .clone()
            .unwrap_or_else(|| user.name.clone());
        let avatar = user
            .avatar_url()
            .or_else(|| Some(user.default_avatar_url()));
        return (display_name, user.name.clone(), avatar);
    }
    (
        fallback_display_name.to_string(),
        fallback_handle.to_string(),
        None,
    )
}

fn format_author(display_name: &str, handle: &str, uid: u64) -> String {
    let display_name = if display_name.is_empty() {
        "未知使用者"
    } else {
        display_name
    };
    if handle.is_empty() {
        format!("**{display_name}**\nUID `{uid}`")
    } else {
        format!("**{display_name}**\n@{handle} · UID `{uid}`")
    }
}

fn format_time(value: &str) -> String {
    DateTime::parse_from_rfc3339(value)
        .map(|timestamp| format!("<t:{}:f>", timestamp.timestamp()))
        .unwrap_or_else(|_| value.to_string())
}

fn public_link(guild_id: i64, channel_id: i64, message_id: i64) -> String {
    format!("https://discord.com/channels/{guild_id}/{channel_id}/{message_id}")
}

fn record_log_embed(envelope: &Envelope) -> CreateEmbed {
    let mut embed = CreateEmbed::new()
        .title(format!("匿名水星 #{} — 紀錄", envelope.anonymous_id))
        .description(&envelope.content)
        .color(0x5865f2)
        .field("作者雜湊", format!("`{}`", envelope.author_hash), false)
        .field("訊息時間", format_time(&envelope.created_at), true)
        .field(
            "原始訊息",
            public_link(
                envelope.guild_id,
                envelope.public_channel_id,
                envelope.public_message_id,
            ),
            false,
        );
    if let Some(url) = &envelope.image_url {
        embed = embed.image(url);
    }
    embed
}

fn reveal_embed(
    row: &GuardianRow,
    uid: u64,
    display_name: &str,
    handle: &str,
    avatar: Option<&str>,
    revealer: u64,
) -> CreateEmbed {
    let mut embed = CreateEmbed::new()
        .title(format!("匿名水星 #{} — 作者揭露", row.anonymous_id))
        .description(&row.content)
        .color(0xed4245)
        .field("作者", format_author(display_name, handle, uid), false)
        .field("揭露者", format!("<@{revealer}>"), true)
        .field("訊息時間", format_time(&row.created_at), true)
        .field("作者雜湊", format!("`{}`", row.author_hash), false)
        .field(
            "原始訊息",
            public_link(row.guild_id, row.public_channel_id, row.public_message_id),
            false,
        );
    if let Some(url) = &row.image_url {
        embed = embed.image(url);
    }
    if let Some(url) = avatar {
        embed = embed.thumbnail(url);
    }
    embed
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                let _ = signal.recv().await;
            }
            Err(err) => {
                log::error!("guardian: failed to listen for SIGTERM: {err}");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_envelope() -> Envelope {
        Envelope {
            schema: 1,
            anonymous_id: 7,
            public_message_id: 100,
            guild_id: 1,
            public_channel_id: 2,
            content: "hello".into(),
            image_url: None,
            author_hash: "hash".into(),
            ciphertext: "Y2lwaGVydGV4dA==".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
        }
    }

    fn setup_db() -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(SCHEMA).unwrap();
        connection
    }

    #[test]
    fn envelopes_are_deduplicated_by_message_and_envelope() {
        let connection = setup_db();
        let envelope = sample_envelope();
        assert!(insert_envelope(&connection, 500, &envelope, b"ct").unwrap());
        assert!(!insert_envelope(&connection, 500, &envelope, b"ct").unwrap());
        assert!(!insert_envelope(&connection, 501, &envelope, b"ct").unwrap());

        let row = row_by_public_message_id(&connection, 100)
            .unwrap()
            .expect("row");
        assert_eq!(row.anonymous_id, 7);
        assert_eq!(row.ciphertext, b"ct");
    }

    #[test]
    fn reveal_is_idempotent() {
        let connection = setup_db();
        let envelope = sample_envelope();
        insert_envelope(&connection, 500, &envelope, b"ct").unwrap();

        assert!(mark_revealed(&connection, 7, 42, Utc::now()).unwrap());
        assert!(!mark_revealed(&connection, 7, 42, Utc::now()).unwrap());
        unmark_revealed(&connection, 7).unwrap();
        assert!(mark_revealed(&connection, 7, 42, Utc::now()).unwrap());
    }

    #[test]
    fn only_the_revealer_skull_triggers() {
        let skull = ReactionType::Unicode("💀".to_string());
        let other = ReactionType::Unicode("👎".to_string());
        assert!(is_reveal_reaction(&skull, 7, 7));
        assert!(!is_reveal_reaction(&skull, 8, 7));
        assert!(!is_reveal_reaction(&other, 7, 7));
    }

    #[test]
    fn author_renders_name_handle_and_uid() {
        assert_eq!(
            format_author("惡靈", "oreki", 123456789),
            "**惡靈**\n@oreki · UID `123456789`"
        );
        assert_eq!(format_author("", "", 1), "**未知使用者**\nUID `1`");
    }
}
