use crate::error::ServerError;
use chrono::NaiveDate;
use rusqlite::{Row, Transaction, types::Type};
use sea_query::{Expr, IdenStatic, Order, Query, SqliteQueryBuilder, enum_def};
use sea_query_rusqlite::RusqliteBinder;
use serde::{Deserialize, Serialize};
use serde_json::{from_str, to_string};

// Penalty state constants
// pub const PENALTY_STATE_INACTIVE: i32 = 0;
// pub const PENALTY_STATE_NOT_STARTED: i32 = 1;
// pub const PENALTY_STATE_IN_PROGRESS: i32 = 2;
// pub const PENALTY_STATE_BARELY_DONE: i32 = 3;
// pub const PENALTY_STATE_COMPLETED: i32 = 4;

#[derive(Debug, Serialize, Deserialize, Clone)]
#[enum_def]
pub struct Penalty {
    pub id: i64,
    pub date: NaiveDate,
    pub name: String,
    pub detail: String,
    pub state: i32,
    pub history: Vec<(i32, NaiveDate)>,
}

/// Result of a delete that also reports how the remaining rows were renumbered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteReport {
    /// Number of rows deleted.
    pub deleted: usize,
    /// `(old_id, new_id)` for every row shifted down by the compaction.
    pub reindexed: Vec<(i64, i64)>,
}

impl TryFrom<&Row<'_>> for Penalty {
    type Error = rusqlite::Error;

    fn try_from(value: &Row<'_>) -> Result<Self, Self::Error> {
        let history_json: String = value.get(PenaltyIden::History.as_str())?;
        let history: Vec<(i32, NaiveDate)> = from_str(&history_json).map_err(|err| {
            rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(err))
        })?;

        let date_str: String = value.get(PenaltyIden::Date.as_str())?;
        let date = NaiveDate::parse_from_str(&date_str, "%Y-%m-%d").map_err(|err| {
            rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(err))
        })?;

        Ok(Self {
            id: value.get(PenaltyIden::Id.as_str())?,
            date,
            name: value.get(PenaltyIden::Name.as_str())?,
            detail: value.get(PenaltyIden::Detail.as_str())?,
            state: value.get(PenaltyIden::State.as_str())?,
            history,
        })
    }
}

impl Penalty {
    fn history_json(&self) -> Result<String, ServerError> {
        Ok(to_string(
            &self
                .history
                .iter()
                .map(|(state, date)| (i32::from(*state), *date))
                .collect::<Vec<_>>(),
        )?)
    }

    pub fn insert(&mut self, transaction: &Transaction) -> Result<(), ServerError> {
        let history_json = self.history_json()?;
        let (query, values) = Query::insert()
            .into_table(PenaltyIden::Table)
            .columns([
                PenaltyIden::Date,
                PenaltyIden::Name,
                PenaltyIden::Detail,
                PenaltyIden::State,
                PenaltyIden::History,
            ])
            .values([
                self.date.format("%Y-%m-%d").to_string().into(),
                self.name.clone().into(),
                self.detail.clone().into(),
                self.state.into(),
                history_json.into(),
            ])?
            .build_rusqlite(SqliteQueryBuilder);

        transaction.execute(&query, &*values.as_params())?;

        self.id = transaction.last_insert_rowid();

        Ok(())
    }

    /// Return penalties ordered by id so `limit`/`offset` pagination is stable.
    pub fn all(
        transaction: &Transaction,
        limit: Option<u64>,
        offset: u64,
    ) -> Result<Vec<Self>, ServerError> {
        let mut query = Query::select()
            .columns([
                PenaltyIden::Id,
                PenaltyIden::Date,
                PenaltyIden::Name,
                PenaltyIden::Detail,
                PenaltyIden::State,
                PenaltyIden::History,
            ])
            .from(PenaltyIden::Table)
            .order_by(PenaltyIden::Id, Order::Asc)
            .to_owned();

        if let Some(limit) = limit {
            query.limit(limit);
        }
        if offset > 0 {
            // SQLite only accepts OFFSET together with LIMIT.
            if limit.is_none() {
                query.limit(i64::MAX as u64);
            }
            query.offset(offset);
        }

        let (query, values) = query.build_rusqlite(SqliteQueryBuilder);

        let mut statement = transaction.prepare(&query)?;
        let penalties = statement
            .query_and_then(&*values.as_params(), |row| Penalty::try_from(row))?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(penalties)
    }

    pub fn count(transaction: &Transaction) -> Result<i64, ServerError> {
        let (query, values) = Query::select()
            .expr(Expr::col(PenaltyIden::Id).count())
            .from(PenaltyIden::Table)
            .build_rusqlite(SqliteQueryBuilder);

        let count = transaction.query_row(&query, &*values.as_params(), |row| row.get(0))?;

        Ok(count)
    }

    pub fn by_id(id: i64, transaction: &Transaction) -> Result<Option<Self>, ServerError> {
        let (query, values) = Query::select()
            .columns([
                PenaltyIden::Id,
                PenaltyIden::Date,
                PenaltyIden::Name,
                PenaltyIden::Detail,
                PenaltyIden::State,
                PenaltyIden::History,
            ])
            .from(PenaltyIden::Table)
            .and_where(Expr::col(PenaltyIden::Id).eq(id))
            .build_rusqlite(SqliteQueryBuilder);

        let mut statement = transaction.prepare(&query)?;
        let penalty = statement
            .query_and_then(&*values.as_params(), |row| Penalty::try_from(row))?
            .next();

        Ok(penalty.transpose()?)
    }

    pub fn update(&self, transaction: &Transaction) -> Result<usize, ServerError> {
        let history_json = self.history_json()?;

        let (query, values) = Query::update()
            .table(PenaltyIden::Table)
            .values([
                (
                    PenaltyIden::Date,
                    self.date.format("%Y-%m-%d").to_string().into(),
                ),
                (PenaltyIden::Name, self.name.clone().into()),
                (PenaltyIden::Detail, self.detail.clone().into()),
                (PenaltyIden::State, self.state.into()),
                (PenaltyIden::History, history_json.into()),
            ])
            .and_where(Expr::col(PenaltyIden::Id).eq(self.id))
            .build_rusqlite(SqliteQueryBuilder);
        let affected = transaction.execute(&query, &*values.as_params())?;
        Ok(affected as usize)
    }

    /// Update only the detail column, leaving history and status untouched.
    pub fn update_detail(&self, transaction: &Transaction) -> Result<usize, ServerError> {
        let (query, values) = Query::update()
            .table(PenaltyIden::Table)
            .value(PenaltyIden::Detail, self.detail.clone())
            .and_where(Expr::col(PenaltyIden::Id).eq(self.id))
            .build_rusqlite(SqliteQueryBuilder);
        let affected = transaction.execute(&query, &*values.as_params())?;
        Ok(affected as usize)
    }

    /// Update only the history column, leaving detail and status untouched.
    pub fn update_history(&self, transaction: &Transaction) -> Result<usize, ServerError> {
        let history_json = self.history_json()?;

        let (query, values) = Query::update()
            .table(PenaltyIden::Table)
            .value(PenaltyIden::History, history_json)
            .and_where(Expr::col(PenaltyIden::Id).eq(self.id))
            .build_rusqlite(SqliteQueryBuilder);
        let affected = transaction.execute(&query, &*values.as_params())?;
        Ok(affected as usize)
    }

    /// Delete this row, returning the number of rows removed.
    ///
    /// Kept as the plain-call wrapper; handlers that need the reindex details
    /// use [`Self::delete_with_report`].
    #[allow(dead_code)]
    pub fn delete(&self, transaction: &Transaction) -> Result<usize, ServerError> {
        Ok(self.delete_with_report(transaction)?.deleted)
    }

    /// Delete this row and report which later rows were renumbered by the
    /// gap-free compaction.
    pub fn delete_with_report(
        &self,
        transaction: &Transaction,
    ) -> Result<DeleteReport, ServerError> {
        let mut statement =
            transaction.prepare("SELECT id FROM penalty WHERE id > ?1 ORDER BY id")?;
        let later_ids = statement
            .query_map([self.id], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(statement);

        let affected = transaction.execute("DELETE FROM penalty WHERE id = ?1", [self.id])?;

        let reindexed = if affected > 0 {
            compact_ids_after(self.id, transaction)?;
            later_ids
                .into_iter()
                .map(|old_id| (old_id, old_id - 1))
                .collect()
        } else {
            Vec::new()
        };

        Ok(DeleteReport {
            deleted: affected as usize,
            reindexed,
        })
    }
}

/// Keep ids gap-free (1..N) after a delete. Move the later rows out of the way
/// first so the downward shift can never collide with a primary key. The
/// offset is derived from the current maximum id, so this stays correct above
/// any fixed row count.
fn compact_ids_after(deleted_id: i64, transaction: &Transaction) -> Result<(), ServerError> {
    let max_id: i64 =
        transaction.query_row("SELECT COALESCE(MAX(id), 0) FROM penalty", [], |row| {
            row.get(0)
        })?;
    let offset = max_id.saturating_add(1).max(1);

    transaction.execute(
        "UPDATE penalty SET id = id + ?1 WHERE id > ?2",
        [offset, deleted_id],
    )?;
    transaction.execute(
        "UPDATE penalty SET id = id - ?1 - 1 WHERE id > ?1",
        [offset],
    )?;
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

    #[test]
    fn insert_and_find() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let mut penalty = Penalty {
            id: 0,
            date: NaiveDate::from_ymd_opt(2025, 10, 5).expect("valid date"),
            name: "Test Penalty".into(),
            detail: "<p>Test detail</p>".into(),
            state: 1,
            history: vec![],
        };

        let tran = conn.transaction()?;
        penalty.insert(&tran)?;
        let id = penalty.id;
        tran.commit()?;

        let tran = conn.transaction()?;
        let fetched = Penalty::by_id(id, &tran)?.expect("penalty");
        assert_eq!(id, fetched.id);
        assert_eq!(penalty.name, fetched.name);
        assert_eq!(penalty.detail, fetched.detail);
        assert_eq!(penalty.state, fetched.state);
        assert_eq!(penalty.history, fetched.history);
        assert_eq!(penalty.date, fetched.date);
        tran.finish()?;

        Ok(())
    }

    #[test]
    fn list_and_delete() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let mut first = Penalty {
            id: 0,
            date: NaiveDate::from_ymd_opt(2025, 10, 1).expect("valid date"),
            name: "First Penalty".into(),
            detail: "<p>First detail</p>".into(),
            state: 0,
            history: vec![(0, NaiveDate::from_ymd_opt(2025, 10, 1).expect("valid date"))],
        };
        let mut second = Penalty {
            id: 0,
            date: NaiveDate::from_ymd_opt(2025, 10, 2).expect("valid date"),
            name: "Second Penalty".into(),
            detail: "<p>Second detail</p>".into(),
            state: 2,
            history: vec![],
        };

        let tran = conn.transaction()?;
        first.insert(&tran)?;
        second.insert(&tran)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let all = Penalty::all(&tran, None, 0)?;
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].detail, "<p>First detail</p>");
        assert_eq!(
            all[0].history,
            vec![(0, NaiveDate::from_ymd_opt(2025, 10, 1).expect("valid date"))]
        );
        assert_eq!(all[1].detail, "<p>Second detail</p>");
        assert_eq!(Penalty::count(&tran)?, 2);
        tran.finish()?;

        let tran = conn.transaction()?;
        let deleted = second.delete(&tran)?;
        assert_eq!(deleted, 1);
        tran.commit()?;

        let tran = conn.transaction()?;
        let all = Penalty::all(&tran, None, 0)?;
        assert_eq!(all.len(), 1);
        // Deleting the last penalty compacts the remaining ids.
        assert_eq!(all[0].id, 1);
        assert_eq!(all[0].name, "First Penalty");
        assert_eq!(all[0].detail, "<p>First detail</p>");
        assert_eq!(
            all[0].history,
            vec![(0, NaiveDate::from_ymd_opt(2025, 10, 1).expect("valid date"))]
        );
        tran.finish()?;

        Ok(())
    }

    fn sample_penalty(name: &str) -> Penalty {
        Penalty {
            id: 0,
            date: NaiveDate::from_ymd_opt(2025, 10, 5).expect("valid date"),
            name: name.into(),
            detail: format!("<p>{name}</p>"),
            state: 1,
            history: vec![],
        }
    }

    #[test]
    fn paginates_penalties() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;
        for name in ["A", "B", "C"] {
            sample_penalty(name).insert(&tran)?;
        }
        tran.commit()?;

        let tran = conn.transaction()?;
        let first = Penalty::all(&tran, Some(2), 0)?;
        assert_eq!(first.iter().map(|p| p.id).collect::<Vec<_>>(), vec![1, 2]);
        let second = Penalty::all(&tran, Some(2), 2)?;
        assert_eq!(second.iter().map(|p| p.id).collect::<Vec<_>>(), vec![3]);
        assert_eq!(Penalty::count(&tran)?, 3);
        tran.finish()?;

        Ok(())
    }

    #[test]
    fn delete_keeps_ids_contiguous() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let mut penalties = Vec::new();
        let tran = conn.transaction()?;
        for name in ["A", "B", "C"] {
            let mut penalty = sample_penalty(name);
            penalty.insert(&tran)?;
            penalties.push(penalty);
        }
        tran.commit()?;

        let tran = conn.transaction()?;
        assert_eq!(penalties[1].delete(&tran)?, 1);
        tran.commit()?;

        let tran = conn.transaction()?;
        let all = Penalty::all(&tran, None, 0)?;
        assert_eq!(
            all.iter()
                .map(|p| (p.id, p.name.as_str()))
                .collect::<Vec<_>>(),
            vec![(1, "A"), (2, "C")]
        );

        // The next insert continues right after the compacted sequence.
        let mut next = sample_penalty("D");
        next.insert(&tran)?;
        assert_eq!(next.id, 3);
        tran.commit()?;

        Ok(())
    }

    #[test]
    fn delete_with_report_records_reindexed_ids() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let mut penalties = Vec::new();
        let tran = conn.transaction()?;
        for name in ["A", "B", "C"] {
            let mut penalty = sample_penalty(name);
            penalty.insert(&tran)?;
            penalties.push(penalty);
        }
        tran.commit()?;

        let tran = conn.transaction()?;
        let report = penalties[1].delete_with_report(&tran)?;
        assert_eq!(report.deleted, 1);
        assert_eq!(report.reindexed, vec![(3, 2)]);
        tran.commit()?;

        let tran = conn.transaction()?;
        let all = Penalty::all(&tran, None, 0)?;
        assert_eq!(all.iter().map(|p| p.id).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(
            all.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            vec!["A", "C"]
        );
        tran.finish()?;

        Ok(())
    }

    #[test]
    fn partial_updates_only_touch_their_column() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let mut penalty = sample_penalty("Original");
        penalty.history = vec![(1, NaiveDate::from_ymd_opt(2025, 10, 5).unwrap())];

        let tran = conn.transaction()?;
        penalty.insert(&tran)?;
        let id = penalty.id;
        tran.commit()?;

        let tran = conn.transaction()?;
        let mut changed_detail = Penalty::by_id(id, &tran)?.expect("penalty");
        changed_detail.detail = "<p>New detail</p>".into();
        assert_eq!(changed_detail.update_detail(&tran)?, 1);
        tran.commit()?;

        let tran = conn.transaction()?;
        let fetched = Penalty::by_id(id, &tran)?.expect("penalty");
        assert_eq!(fetched.detail, "<p>New detail</p>");
        assert_eq!(fetched.history, penalty.history);
        assert_eq!(fetched.name, penalty.name);
        tran.finish()?;

        let tran = conn.transaction()?;
        let mut changed_history = Penalty::by_id(id, &tran)?.expect("penalty");
        changed_history.history.clear();
        assert_eq!(changed_history.update_history(&tran)?, 1);
        tran.commit()?;

        let tran = conn.transaction()?;
        let fetched = Penalty::by_id(id, &tran)?.expect("penalty");
        assert_eq!(fetched.detail, "<p>New detail</p>");
        assert!(fetched.history.is_empty());
        tran.finish()?;

        Ok(())
    }

    #[test]
    fn update_penalty() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let mut penalty = Penalty {
            id: 0,
            date: NaiveDate::from_ymd_opt(2025, 10, 5).expect("valid date"),
            name: "Original Name".into(),
            detail: "<p>Original detail</p>".into(),
            state: 1,
            history: vec![(1, NaiveDate::from_ymd_opt(2025, 10, 5).unwrap())],
        };

        let tran = conn.transaction()?;
        penalty.insert(&tran)?;
        let id = penalty.id;
        tran.commit()?;

        // Update the penalty
        let updated_penalty = Penalty {
            id,
            date: NaiveDate::from_ymd_opt(2025, 10, 6).expect("valid date"),
            name: "Updated Name".into(),
            detail: "<p>Updated detail</p>".into(),
            state: 4,
            history: vec![
                (1, NaiveDate::from_ymd_opt(2025, 10, 5).unwrap()),
                (4, NaiveDate::from_ymd_opt(2025, 10, 6).unwrap()),
            ],
        };

        let tran = conn.transaction()?;
        let affected = updated_penalty.update(&tran)?;
        assert_eq!(affected, 1);
        tran.commit()?;

        // Fetch and verify
        let tran = conn.transaction()?;
        let fetched = Penalty::by_id(id, &tran)?.expect("penalty");
        assert_eq!(fetched.id, id);
        assert_eq!(fetched.name, "Updated Name");
        assert_eq!(fetched.detail, "<p>Updated detail</p>");
        assert_eq!(fetched.state, 4);
        assert_eq!(fetched.history.len(), 2);
        assert_eq!(fetched.date, NaiveDate::from_ymd_opt(2025, 10, 6).unwrap());
        tran.finish()?;

        Ok(())
    }

    #[test]
    fn by_id_not_found() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;
        let result = Penalty::by_id(999, &tran)?;
        assert!(result.is_none());
        tran.finish()?;
        Ok(())
    }
}
