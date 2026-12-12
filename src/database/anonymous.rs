use crate::error::ServerError;
use chrono::{DateTime, Utc};
use rusqlite::{OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};

const MESSAGE_COLUMNS: &str = "id, author_hash, content, image_url, guild_id, \
     public_channel_id, public_message_id, created_at, guardian_ciphertext, \
     guardian_status, guardian_envelope_id, guardian_sent_at, guardian_attempt_at";

/// One anonymous post. The author is deliberately absent: the UID only exists
/// inside the age ciphertext addressed to the guardian bot.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AnonymousMessage {
    pub id: i64,
    pub author_hash: String,
    pub content: String,
    pub image_url: Option<String>,
    pub guild_id: i64,
    pub public_channel_id: i64,
    pub public_message_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub guardian_ciphertext: Option<Vec<u8>>,
    pub guardian_status: String,
    pub guardian_envelope_id: Option<i64>,
    pub guardian_sent_at: Option<DateTime<Utc>>,
    pub guardian_attempt_at: Option<DateTime<Utc>>,
}

impl TryFrom<&Row<'_>> for AnonymousMessage {
    type Error = rusqlite::Error;

    fn try_from(value: &Row<'_>) -> Result<Self, Self::Error> {
        Ok(Self {
            id: value.get("id")?,
            author_hash: value.get("author_hash")?,
            content: value.get("content")?,
            image_url: value.get("image_url")?,
            guild_id: value.get("guild_id")?,
            public_channel_id: value.get("public_channel_id")?,
            public_message_id: value.get("public_message_id")?,
            created_at: value.get("created_at")?,
            guardian_ciphertext: value.get("guardian_ciphertext")?,
            guardian_status: value.get("guardian_status")?,
            guardian_envelope_id: value.get("guardian_envelope_id")?,
            guardian_sent_at: value.get("guardian_sent_at")?,
            guardian_attempt_at: value.get("guardian_attempt_at")?,
        })
    }
}

/// Insert a pending row. The ciphertext is written in the same transaction
/// immediately afterwards, so a committed row always has its escrow payload.
pub fn insert_pending(
    transaction: &Transaction,
    message: &AnonymousMessage,
) -> Result<i64, ServerError> {
    transaction.execute(
        "INSERT INTO anonymous_message
            (author_hash, content, image_url, guild_id, public_channel_id, created_at,
             guardian_status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending')",
        params![
            message.author_hash,
            message.content,
            message.image_url,
            message.guild_id,
            message.public_channel_id,
            message.created_at,
        ],
    )?;
    Ok(transaction.last_insert_rowid())
}

pub fn set_ciphertext(
    transaction: &Transaction,
    id: i64,
    ciphertext: &[u8],
) -> Result<(), ServerError> {
    transaction.execute(
        "UPDATE anonymous_message SET guardian_ciphertext = ?1 WHERE id = ?2",
        params![ciphertext, id],
    )?;
    Ok(())
}

pub fn set_public_message_id(
    transaction: &Transaction,
    id: i64,
    public_message_id: i64,
) -> Result<(), ServerError> {
    transaction.execute(
        "UPDATE anonymous_message SET public_message_id = ?1 WHERE id = ?2",
        params![public_message_id, id],
    )?;
    Ok(())
}

pub fn by_id(transaction: &Transaction, id: i64) -> Result<Option<AnonymousMessage>, ServerError> {
    let query = format!("SELECT {MESSAGE_COLUMNS} FROM anonymous_message WHERE id = ?1");
    let mut statement = transaction.prepare(&query)?;
    let message = statement
        .query_row([id], |row| AnonymousMessage::try_from(row))
        .optional()?;
    Ok(message)
}

/// Atomically take ownership of one pending envelope.
pub fn claim_pending(
    transaction: &Transaction,
    id: i64,
    attempted_at: DateTime<Utc>,
) -> Result<bool, ServerError> {
    let affected = transaction.execute(
        "UPDATE anonymous_message
            SET guardian_status = 'sending', guardian_attempt_at = ?1
          WHERE id = ?2 AND guardian_status = 'pending'",
        params![attempted_at, id],
    )?;
    Ok(affected == 1)
}

pub fn mark_pending(transaction: &Transaction, id: i64) -> Result<(), ServerError> {
    transaction.execute(
        "UPDATE anonymous_message SET guardian_status = 'pending' WHERE id = ?1",
        [id],
    )?;
    Ok(())
}

pub fn mark_sent(
    transaction: &Transaction,
    id: i64,
    envelope_id: i64,
    sent_at: DateTime<Utc>,
) -> Result<(), ServerError> {
    transaction.execute(
        "UPDATE anonymous_message
            SET guardian_status = 'sent', guardian_envelope_id = ?1, guardian_sent_at = ?2
          WHERE id = ?3",
        params![envelope_id, sent_at, id],
    )?;
    Ok(())
}

/// Return rows stuck in `sending` (a crash between claim and send) to the
/// retry queue. Called once at startup.
pub fn reset_sending(transaction: &Transaction) -> Result<(), ServerError> {
    transaction.execute(
        "UPDATE anonymous_message SET guardian_status = 'pending'
          WHERE guardian_status = 'sending'",
        [],
    )?;
    Ok(())
}

pub fn pending_ids(transaction: &Transaction) -> Result<Vec<i64>, ServerError> {
    let mut statement = transaction.prepare(
        "SELECT id FROM anonymous_message
          WHERE guardian_status = 'pending'
            AND public_message_id IS NOT NULL
            AND guardian_ciphertext IS NOT NULL
          ORDER BY id",
    )?;
    let ids = statement
        .query_map([], |row| row.get::<_, i64>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ids)
}

pub fn delete_message(transaction: &Transaction, id: i64) -> Result<(), ServerError> {
    transaction.execute("DELETE FROM anonymous_message WHERE id = ?1", [id])?;
    Ok(())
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

    fn sample_message() -> AnonymousMessage {
        AnonymousMessage {
            id: 0,
            author_hash: "hash".to_string(),
            content: "hello".to_string(),
            image_url: None,
            guild_id: 1,
            public_channel_id: 2,
            public_message_id: None,
            created_at: Utc::now(),
            guardian_ciphertext: None,
            guardian_status: "pending".to_string(),
            guardian_envelope_id: None,
            guardian_sent_at: None,
            guardian_attempt_at: None,
        }
    }

    #[test]
    fn insert_claim_and_send() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let now = Utc::now();
        let tran = conn.transaction()?;
        let id = insert_pending(&tran, &sample_message())?;
        set_ciphertext(&tran, id, b"ciphertext")?;
        set_public_message_id(&tran, id, 100)?;
        assert!(claim_pending(&tran, id, now)?);
        assert!(!claim_pending(&tran, id, now)?);
        mark_sent(&tran, id, 200, now)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let message = by_id(&tran, id)?.expect("message");
        assert_eq!(message.guardian_status, "sent");
        assert_eq!(message.public_message_id, Some(100));
        assert_eq!(message.guardian_envelope_id, Some(200));
        assert_eq!(
            message.guardian_ciphertext.as_deref(),
            Some(&b"ciphertext"[..])
        );
        tran.finish()?;
        Ok(())
    }

    #[test]
    fn pending_ids_require_a_public_post_and_ciphertext() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let now = Utc::now();
        let tran = conn.transaction()?;
        let ready = insert_pending(&tran, &sample_message())?;
        set_ciphertext(&tran, ready, b"ct")?;
        set_public_message_id(&tran, ready, 100)?;

        let no_public = insert_pending(&tran, &sample_message())?;
        set_ciphertext(&tran, no_public, b"ct")?;

        let no_ciphertext = insert_pending(&tran, &sample_message())?;
        set_public_message_id(&tran, no_ciphertext, 101)?;

        assert_eq!(pending_ids(&tran)?, vec![ready]);
        assert!(claim_pending(&tran, ready, now)?);
        assert!(pending_ids(&tran)?.is_empty());
        tran.commit()?;

        let tran = conn.transaction()?;
        reset_sending(&tran)?;
        let ids = pending_ids(&tran)?;
        assert!(ids.contains(&ready));
        assert!(!ids.contains(&no_public));
        assert!(!ids.contains(&no_ciphertext));
        tran.commit()?;
        Ok(())
    }

    #[test]
    fn delete_removes_the_row() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;
        let id = insert_pending(&tran, &sample_message())?;
        delete_message(&tran, id)?;
        assert!(by_id(&tran, id)?.is_none());
        tran.commit()?;
        Ok(())
    }
}
