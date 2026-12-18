use crate::error::ServerError;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use rusqlite::Transaction;
use sea_query::{Expr, Iden, OnConflict, Query, SqliteQueryBuilder};
use sea_query_rusqlite::RusqliteBinder;

/// 綁定冷卻時間：同一個 Discord 帳號 2 小時內只能成功綁定一次 YouTube 頻道。
pub const LINK_COOLDOWN: ChronoDuration = ChronoDuration::hours(2);

#[derive(Debug, Iden)]
#[iden = "link_cooldown"]
enum LinkCooldownIden {
    Table,
    DiscordId,
    LastLinkedAt,
}

/// The Discord account's most recent successful channel-link time.
///
/// `None` when the account has never (or not yet) completed a link, so the
/// first binding is never blocked by the cooldown.
pub fn last_linked_at(
    discord_id: u64,
    transaction: &Transaction,
) -> Result<Option<DateTime<Utc>>, ServerError> {
    let (query, values) = Query::select()
        .columns([LinkCooldownIden::LastLinkedAt])
        .from(LinkCooldownIden::Table)
        .and_where(Expr::col(LinkCooldownIden::DiscordId).eq(discord_id))
        .build_rusqlite(SqliteQueryBuilder);

    let mut statement = transaction.prepare(&query)?;
    let mut rows = statement.query(&*values.as_params())?;
    match rows.next()? {
        Some(row) => Ok(Some(row.get(0)?)),
        None => Ok(None),
    }
}

/// Upsert the Discord account's last successful channel-link time.
///
/// `INSERT ... ON CONFLICT(discord_id) DO UPDATE` so every successful binding
/// moves the cooldown window forward instead of failing on the primary key.
pub fn record_linked_at(
    discord_id: u64,
    at: DateTime<Utc>,
    transaction: &Transaction,
) -> Result<(), ServerError> {
    let (query, values) = Query::insert()
        .into_table(LinkCooldownIden::Table)
        .columns([LinkCooldownIden::DiscordId, LinkCooldownIden::LastLinkedAt])
        .values([discord_id.into(), at.into()])?
        .on_conflict(
            OnConflict::column(LinkCooldownIden::DiscordId)
                .update_column(LinkCooldownIden::LastLinkedAt)
                .to_owned(),
        )
        .build_rusqlite(SqliteQueryBuilder);
    transaction.execute(&query, &*values.as_params())?;

    Ok(())
}

/// Remaining cooldown time when the last link happened within
/// [`LINK_COOLDOWN`]; `None` once the window has fully elapsed (exactly two
/// hours counts as elapsed, so `None` lets the next binding through).
///
/// A `last` timestamp in the future (clock skew) is capped at the full window
/// instead of reporting a longer-than-possible wait.
pub fn cooldown_remaining(last: DateTime<Utc>, now: DateTime<Utc>) -> Option<ChronoDuration> {
    let remaining = last + LINK_COOLDOWN - now;
    if remaining <= ChronoDuration::zero() {
        None
    } else {
        Some(remaining.min(LINK_COOLDOWN))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database;
    use chrono::TimeZone;
    use rusqlite::Connection;

    fn setup_conn() -> Result<Connection, ServerError> {
        let mut conn = Connection::open_in_memory()?;
        let tran = conn.transaction()?;
        database::migration::run_migration(&tran)?;
        tran.commit()?;
        Ok(conn)
    }

    fn at(h: u32, m: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 18, h, m, 0).unwrap()
    }

    #[test]
    fn cooldown_remaining_is_full_window_right_after_a_link() -> Result<(), ServerError> {
        let last = at(10, 0);
        assert_eq!(
            cooldown_remaining(last, last + ChronoDuration::seconds(1)),
            Some(LINK_COOLDOWN - ChronoDuration::seconds(1))
        );

        Ok(())
    }

    #[test]
    fn cooldown_remaining_counts_down_until_two_hours() -> Result<(), ServerError> {
        let last = at(10, 0);
        assert_eq!(
            cooldown_remaining(last, last + ChronoDuration::minutes(30)),
            Some(ChronoDuration::minutes(90)),
            "90 minutes must remain after half an hour"
        );

        Ok(())
    }

    #[test]
    fn cooldown_remaining_is_none_at_exactly_two_hours() -> Result<(), ServerError> {
        let last = at(10, 0);
        let now = last + LINK_COOLDOWN;
        assert_eq!(cooldown_remaining(last, now), None);

        Ok(())
    }

    #[test]
    fn cooldown_remaining_is_none_after_two_hours() -> Result<(), ServerError> {
        let last = at(10, 0);
        assert_eq!(
            cooldown_remaining(last, last + LINK_COOLDOWN + ChronoDuration::seconds(1)),
            None
        );
        assert_eq!(cooldown_remaining(last, at(23, 59)), None);

        Ok(())
    }

    #[test]
    fn cooldown_remaining_caps_future_last_timestamps() -> Result<(), ServerError> {
        // A clock skew putting `last` in the future must never report more
        // than the full window.
        let last = at(10, 0);
        assert_eq!(
            cooldown_remaining(last, last - ChronoDuration::hours(1)),
            Some(LINK_COOLDOWN)
        );

        Ok(())
    }

    #[test]
    fn last_linked_at_is_none_for_unknown_accounts() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;
        assert_eq!(last_linked_at(42, &tran)?, None);

        Ok(())
    }

    #[test]
    fn record_linked_at_upserts_per_discord_id() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;

        let first = at(10, 0);
        record_linked_at(42, first, &tran)?;
        assert_eq!(last_linked_at(42, &tran)?, Some(first));

        // A second record for the same account overwrites the timestamp...
        let second = first + ChronoDuration::minutes(30);
        record_linked_at(42, second, &tran)?;
        assert_eq!(last_linked_at(42, &tran)?, Some(second));

        // ...without affecting other accounts.
        record_linked_at(43, first, &tran)?;
        assert_eq!(last_linked_at(42, &tran)?, Some(second));
        assert_eq!(last_linked_at(43, &tran)?, Some(first));

        tran.commit()?;
        Ok(())
    }

    #[test]
    fn recorded_timestamp_round_trips_with_subsecond_precision() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;

        let linked = Utc::now();
        record_linked_at(556_677_888, linked, &tran)?;
        assert_eq!(last_linked_at(556_677_888, &tran)?, Some(linked));

        tran.commit()?;
        Ok(())
    }

    #[test]
    fn link_cooldown_is_two_hours() {
        assert_eq!(LINK_COOLDOWN, ChronoDuration::hours(2));
        assert_eq!(LINK_COOLDOWN.num_minutes(), 120);
    }
}
