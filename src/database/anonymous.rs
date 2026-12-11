use crate::error::ServerError;
use chrono::{DateTime, Utc};
use rusqlite::{OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};

const MESSAGE_COLUMNS: &str = "id, session_id, author_hash, content, image_url, guild_id, \
     public_channel_id, public_message_id, record_channel_id, record_message_id, created_at, \
     revealed_at, revealed_by";

const SESSION_COLUMNS: &str = "id, started_at, ended_at, status, record_channel_id, \
     dump_message_id, author_count";

/// One anonymous post. The author is deliberately absent: only the per-session
/// HMAC and the in-memory escrow map can identify them.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AnonymousMessage {
    pub id: i64,
    pub session_id: String,
    pub author_hash: String,
    pub content: String,
    pub image_url: Option<String>,
    pub guild_id: i64,
    pub public_channel_id: i64,
    pub public_message_id: Option<i64>,
    pub record_channel_id: Option<i64>,
    pub record_message_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub revealed_at: Option<DateTime<Utc>>,
    pub revealed_by: Option<i64>,
}

impl TryFrom<&Row<'_>> for AnonymousMessage {
    type Error = rusqlite::Error;

    fn try_from(value: &Row<'_>) -> Result<Self, Self::Error> {
        Ok(Self {
            id: value.get("id")?,
            session_id: value.get("session_id")?,
            author_hash: value.get("author_hash")?,
            content: value.get("content")?,
            image_url: value.get("image_url")?,
            guild_id: value.get("guild_id")?,
            public_channel_id: value.get("public_channel_id")?,
            public_message_id: value.get("public_message_id")?,
            record_channel_id: value.get("record_channel_id")?,
            record_message_id: value.get("record_message_id")?,
            created_at: value.get("created_at")?,
            revealed_at: value.get("revealed_at")?,
            revealed_by: value.get("revealed_by")?,
        })
    }
}

/// A process lifetime. The dump attachment (when present) is the only place
/// the hash -> author mapping survives a restart.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AnonymousSession {
    pub id: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub status: String,
    pub record_channel_id: Option<i64>,
    pub dump_message_id: Option<i64>,
    pub author_count: i64,
}

impl TryFrom<&Row<'_>> for AnonymousSession {
    type Error = rusqlite::Error;

    fn try_from(value: &Row<'_>) -> Result<Self, Self::Error> {
        Ok(Self {
            id: value.get("id")?,
            started_at: value.get("started_at")?,
            ended_at: value.get("ended_at")?,
            status: value.get("status")?,
            record_channel_id: value.get("record_channel_id")?,
            dump_message_id: value.get("dump_message_id")?,
            author_count: value.get("author_count")?,
        })
    }
}

/// Insert the session row on the first anonymous post of this process.
pub fn ensure_session(
    transaction: &Transaction,
    id: &str,
    started_at: DateTime<Utc>,
) -> Result<(), ServerError> {
    transaction.execute(
        "INSERT OR IGNORE INTO anonymous_session (id, started_at, status, author_count)
         VALUES (?1, ?2, 'active', 0)",
        params![id, started_at],
    )?;
    Ok(())
}

/// Insert a message and return its anonymous number.
pub fn insert_message(
    transaction: &Transaction,
    message: &AnonymousMessage,
) -> Result<i64, ServerError> {
    transaction.execute(
        "INSERT INTO anonymous_message
            (session_id, author_hash, content, image_url, guild_id, public_channel_id,
             record_channel_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            message.session_id,
            message.author_hash,
            message.content,
            message.image_url,
            message.guild_id,
            message.public_channel_id,
            message.record_channel_id,
            message.created_at,
        ],
    )?;
    Ok(transaction.last_insert_rowid())
}

/// Record the Discord message IDs after the posts succeed.
pub fn set_message_ids(
    transaction: &Transaction,
    id: i64,
    public_message_id: i64,
    record_message_id: Option<i64>,
) -> Result<(), ServerError> {
    transaction.execute(
        "UPDATE anonymous_message
            SET public_message_id = ?1, record_message_id = ?2
          WHERE id = ?3",
        params![public_message_id, record_message_id, id],
    )?;
    Ok(())
}

pub fn delete_message(transaction: &Transaction, id: i64) -> Result<(), ServerError> {
    transaction.execute("DELETE FROM anonymous_message WHERE id = ?1", [id])?;
    Ok(())
}

pub fn by_public_message_id(
    transaction: &Transaction,
    public_message_id: i64,
) -> Result<Option<AnonymousMessage>, ServerError> {
    let query =
        format!("SELECT {MESSAGE_COLUMNS} FROM anonymous_message WHERE public_message_id = ?1");
    let mut statement = transaction.prepare(&query)?;
    let message = statement
        .query_row([public_message_id], |row| AnonymousMessage::try_from(row))
        .optional()?;
    Ok(message)
}

/// Atomically claim the reveal. Returns false when another reaction already
/// revealed the message.
pub fn mark_revealed(
    transaction: &Transaction,
    id: i64,
    revealed_by: i64,
    revealed_at: DateTime<Utc>,
) -> Result<bool, ServerError> {
    let affected = transaction.execute(
        "UPDATE anonymous_message
            SET revealed_at = ?1, revealed_by = ?2
          WHERE id = ?3 AND revealed_at IS NULL",
        params![revealed_at, revealed_by, id],
    )?;
    Ok(affected == 1)
}

/// Undo a claimed reveal when posting the reveal embed failed, so a later
/// reaction can retry.
pub fn unmark_revealed(transaction: &Transaction, id: i64) -> Result<(), ServerError> {
    transaction.execute(
        "UPDATE anonymous_message
            SET revealed_at = NULL, revealed_by = NULL
          WHERE id = ?1",
        [id],
    )?;
    Ok(())
}

pub fn session_by_id(
    transaction: &Transaction,
    id: &str,
) -> Result<Option<AnonymousSession>, ServerError> {
    let query = format!("SELECT {SESSION_COLUMNS} FROM anonymous_session WHERE id = ?1");
    let mut statement = transaction.prepare(&query)?;
    let session = statement
        .query_row([id], |row| AnonymousSession::try_from(row))
        .optional()?;
    Ok(session)
}

pub fn mark_session_dumped(
    transaction: &Transaction,
    id: &str,
    ended_at: DateTime<Utc>,
    record_channel_id: i64,
    dump_message_id: i64,
    author_count: i64,
) -> Result<(), ServerError> {
    transaction.execute(
        "UPDATE anonymous_session
            SET ended_at = ?1, status = 'dumped', record_channel_id = ?2,
                dump_message_id = ?3, author_count = ?4
          WHERE id = ?5",
        params![
            ended_at,
            record_channel_id,
            dump_message_id,
            author_count,
            id
        ],
    )?;
    Ok(())
}

pub fn mark_session_lost(
    transaction: &Transaction,
    id: &str,
    ended_at: DateTime<Utc>,
) -> Result<(), ServerError> {
    transaction.execute(
        "UPDATE anonymous_session
            SET ended_at = ?1, status = 'lost'
          WHERE id = ?2",
        params![ended_at, id],
    )?;
    Ok(())
}

/// Mark every still-active session as lost and return the sessions that were
/// changed, for auditing. Sessions are only active while their process is
/// alive, so every row found here belongs to a crashed/ungraceful shutdown.
pub fn orphan_active_sessions(
    transaction: &Transaction,
    ended_at: DateTime<Utc>,
) -> Result<Vec<AnonymousSession>, ServerError> {
    let query = format!("SELECT {SESSION_COLUMNS} FROM anonymous_session WHERE status = 'active'");
    let sessions = {
        let mut statement = transaction.prepare(&query)?;
        statement
            .query_and_then([], |row| AnonymousSession::try_from(row))?
            .collect::<Result<Vec<_>, _>>()?
    };
    transaction.execute(
        "UPDATE anonymous_session
            SET ended_at = ?1, status = 'lost'
          WHERE status = 'active'",
        [ended_at],
    )?;
    Ok(sessions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database;
    use rusqlite::Connection;

    fn setup_conn() -> Result<Connection, ServerError> {
        let mut conn = Connection::open_in_memory()?;
        let tran = conn.transaction()?;
        database::migration::run_migration(&tran)?;
        tran.commit()?;
        Ok(conn)
    }

    fn sample_message(session_id: &str) -> AnonymousMessage {
        AnonymousMessage {
            id: 0,
            session_id: session_id.to_string(),
            author_hash: "hash".to_string(),
            content: "hello".to_string(),
            image_url: None,
            guild_id: 1,
            public_channel_id: 2,
            public_message_id: None,
            record_channel_id: Some(3),
            record_message_id: None,
            created_at: Utc::now(),
            revealed_at: None,
            revealed_by: None,
        }
    }

    #[test]
    fn insert_and_read() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let now = Utc::now();
        let tran = conn.transaction()?;
        ensure_session(&tran, "session", now)?;
        let id = insert_message(&tran, &sample_message("session"))?;
        set_message_ids(&tran, id, 100, Some(200))?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let message = by_public_message_id(&tran, 100)?.expect("message");
        assert_eq!(message.id, id);
        assert_eq!(message.session_id, "session");
        assert_eq!(message.author_hash, "hash");
        assert_eq!(message.record_message_id, Some(200));
        assert!(message.revealed_at.is_none());
        tran.finish()?;
        Ok(())
    }

    #[test]
    fn reveal_is_idempotent() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let now = Utc::now();
        let tran = conn.transaction()?;
        ensure_session(&tran, "session", now)?;
        let id = insert_message(&tran, &sample_message("session"))?;
        assert!(mark_revealed(&tran, id, 42, now)?);
        assert!(!mark_revealed(&tran, id, 42, now)?);
        unmark_revealed(&tran, id)?;
        assert!(mark_revealed(&tran, id, 42, now)?);
        tran.commit()?;
        Ok(())
    }

    #[test]
    fn session_state_transitions() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let now = Utc::now();
        let tran = conn.transaction()?;
        ensure_session(&tran, "session", now)?;
        mark_session_dumped(&tran, "session", now, 5, 6, 7)?;
        let session = session_by_id(&tran, "session")?.expect("session");
        assert_eq!(session.status, "dumped");
        assert_eq!(session.record_channel_id, Some(5));
        assert_eq!(session.dump_message_id, Some(6));
        assert_eq!(session.author_count, 7);
        tran.commit()?;

        let tran = conn.transaction()?;
        ensure_session(&tran, "other", now)?;
        let orphans = orphan_active_sessions(&tran, now)?;
        assert_eq!(orphans.len(), 1);
        assert_eq!(orphans[0].id, "other");
        assert_eq!(
            session_by_id(&tran, "other")?.expect("other").status,
            "lost"
        );
        // The dumped session is untouched.
        assert_eq!(
            session_by_id(&tran, "session")?.expect("session").status,
            "dumped"
        );
        tran.commit()?;
        Ok(())
    }
}
