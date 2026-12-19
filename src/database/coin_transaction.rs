use crate::error::ServerError;
use chrono::{DateTime, Utc};
use rusqlite::{Row, Transaction};
use sea_query::{Expr, IdenStatic, Order, Query, SqliteQueryBuilder, enum_def};
use sea_query_rusqlite::RusqliteBinder;
use serde::{Deserialize, Serialize};

/// One Mercury Coin ledger row, written in the same transaction that changes
/// `user.coin`. `amount` carries the signed delta, `balance` the balance after
/// the change, and `extra` the matching `coin.*` audit record's extra JSON.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[enum_def]
pub struct CoinTransaction {
    pub id: i64,
    pub user_id: i64,
    pub action: String,
    pub amount: i64,
    pub balance: i64,
    pub source: String,
    pub extra: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl TryFrom<&Row<'_>> for CoinTransaction {
    type Error = rusqlite::Error;

    fn try_from(value: &Row<'_>) -> Result<Self, Self::Error> {
        Ok(Self {
            id: value.get(CoinTransactionIden::Id.as_str())?,
            user_id: value.get(CoinTransactionIden::UserId.as_str())?,
            action: value.get(CoinTransactionIden::Action.as_str())?,
            amount: value.get(CoinTransactionIden::Amount.as_str())?,
            balance: value.get(CoinTransactionIden::Balance.as_str())?,
            source: value.get(CoinTransactionIden::Source.as_str())?,
            extra: value.get(CoinTransactionIden::Extra.as_str())?,
            created_at: value.get(CoinTransactionIden::CreatedAt.as_str())?,
        })
    }
}

impl CoinTransaction {
    pub fn insert(&mut self, transaction: &Transaction) -> Result<(), ServerError> {
        let (query, values) = Query::insert()
            .into_table(CoinTransactionIden::Table)
            .columns([
                CoinTransactionIden::UserId,
                CoinTransactionIden::Action,
                CoinTransactionIden::Amount,
                CoinTransactionIden::Balance,
                CoinTransactionIden::Source,
                CoinTransactionIden::Extra,
                CoinTransactionIden::CreatedAt,
            ])
            .values([
                self.user_id.into(),
                self.action.clone().into(),
                self.amount.into(),
                self.balance.into(),
                self.source.clone().into(),
                self.extra.clone().into(),
                self.created_at.into(),
            ])?
            .build_rusqlite(SqliteQueryBuilder);
        transaction.execute(&query, &*values.as_params())?;
        self.id = transaction.last_insert_rowid();

        Ok(())
    }

    /// Return one user's transactions, newest first (`id DESC`), together with
    /// the total number of transactions that match the user filter.
    pub fn by_user(
        user_id: i64,
        limit: usize,
        offset: usize,
        transaction: &Transaction,
    ) -> Result<(Vec<Self>, i64), ServerError> {
        let total = Self::count_by_user(user_id, transaction)?;

        let (query, values) = Query::select()
            .columns([
                CoinTransactionIden::Id,
                CoinTransactionIden::UserId,
                CoinTransactionIden::Action,
                CoinTransactionIden::Amount,
                CoinTransactionIden::Balance,
                CoinTransactionIden::Source,
                CoinTransactionIden::Extra,
                CoinTransactionIden::CreatedAt,
            ])
            .from(CoinTransactionIden::Table)
            .and_where(Expr::col(CoinTransactionIden::UserId).eq(user_id))
            .order_by(CoinTransactionIden::Id, Order::Desc)
            .limit(limit as u64)
            .offset(offset as u64)
            .build_rusqlite(SqliteQueryBuilder);

        let mut statement = transaction.prepare(&query)?;
        let rows = statement
            .query_and_then(&*values.as_params(), |row| CoinTransaction::try_from(row))?
            .collect::<Result<Vec<_>, _>>()?;

        Ok((rows, total))
    }

    fn count_by_user(user_id: i64, transaction: &Transaction) -> Result<i64, ServerError> {
        let (query, values) = Query::select()
            .expr(Expr::col(CoinTransactionIden::Id).count())
            .from(CoinTransactionIden::Table)
            .and_where(Expr::col(CoinTransactionIden::UserId).eq(user_id))
            .build_rusqlite(SqliteQueryBuilder);

        let count = transaction.query_row(&query, &*values.as_params(), |row| row.get(0))?;

        Ok(count)
    }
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

    fn sample(user_id: i64, action: &str, amount: i64, balance: i64) -> CoinTransaction {
        CoinTransaction {
            id: 0,
            user_id,
            action: action.to_string(),
            amount,
            balance,
            source: String::from("test:source"),
            extra: None,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn insert_populates_autoincrement_id() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;

        let mut first = sample(1, "earn", 10, 10);
        first.insert(&tran)?;
        assert_eq!(first.id, 1, "insert must populate the autoincrement id");

        let mut second = sample(1, "adjust", -4, 6);
        second.insert(&tran)?;
        assert_eq!(second.id, 2, "the next insert gets the following id");

        tran.commit()?;
        Ok(())
    }

    #[test]
    fn by_user_returns_rows_newest_first() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;

        for (action, amount, balance) in [
            ("earn", 10, 10),
            ("purchase_booster", -4, 6),
            ("earn", 1, 7),
        ] {
            let mut record = sample(1, action, amount, balance);
            record.insert(&tran)?;
        }
        tran.commit()?;

        let tran = conn.transaction()?;
        let (rows, total) = CoinTransaction::by_user(1, 10, 0, &tran)?;

        assert_eq!(total, 3);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].action, "earn");
        assert_eq!(
            rows[0].amount, 1,
            "rows must come back newest (id DESC) first"
        );
        assert_eq!(rows[0].balance, 7);
        assert_eq!(rows[1].action, "purchase_booster");
        assert_eq!(rows[1].amount, -4);
        assert_eq!(rows[2].action, "earn");
        assert_eq!(rows[2].amount, 10);

        tran.finish()?;
        Ok(())
    }

    #[test]
    fn by_user_paginates_with_limit_and_offset() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;

        for i in 0..5 {
            let mut record = sample(1, "earn", 1, i + 1);
            record.insert(&tran)?;
        }
        tran.commit()?;

        let tran = conn.transaction()?;
        let (rows, total) = CoinTransaction::by_user(1, 2, 1, &tran)?;
        assert_eq!(total, 5, "total must count all matching rows, not the page");
        assert_eq!(
            rows.iter().map(|r| r.balance).collect::<Vec<_>>(),
            vec![4, 3],
            "page 2 (offset 1, newest first) holds balances 4 and 3"
        );

        // An offset past the end yields an empty page without errors.
        let (rows, total) = CoinTransaction::by_user(1, 2, 5, &tran)?;
        assert_eq!(total, 5);
        assert!(rows.is_empty());

        tran.finish()?;
        Ok(())
    }

    #[test]
    fn by_user_keeps_users_isolated() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;

        let mut alice = sample(1, "earn", 10, 10);
        alice.insert(&tran)?;
        let mut bob = sample(2, "adjust", -3, 7);
        bob.insert(&tran)?;
        let mut alice2 = sample(1, "earn", 2, 12);
        alice2.insert(&tran)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let (rows, total) = CoinTransaction::by_user(1, 10, 0, &tran)?;
        assert_eq!(total, 2);
        assert_eq!(rows[0].balance, 12);
        assert_eq!(rows[1].balance, 10);

        let (rows, total) = CoinTransaction::by_user(2, 10, 0, &tran)?;
        assert_eq!(total, 1);
        assert_eq!(rows[0].balance, 7);

        // An unknown user has no rows and a zero total.
        let (rows, total) = CoinTransaction::by_user(3, 10, 0, &tran)?;
        assert_eq!(total, 0);
        assert!(rows.is_empty());

        tran.finish()?;
        Ok(())
    }

    #[test]
    fn extra_round_trips_as_null_or_json_string() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;

        let mut with_extra = sample(1, "earn", 5, 5);
        with_extra.extra = Some(serde_json::json!({ "is_sponsor": true }).to_string());
        with_extra.insert(&tran)?;

        let mut without_extra = sample(1, "adjust", -1, 4);
        without_extra.insert(&tran)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let (rows, total) = CoinTransaction::by_user(1, 10, 0, &tran)?;
        assert_eq!(total, 2);

        assert_eq!(rows[0].extra.as_deref(), None, "no extra must stay NULL");
        let extra: serde_json::Value =
            serde_json::from_str(rows[1].extra.as_deref().expect("extra must be set"))?;
        assert_eq!(extra["is_sponsor"], true);

        tran.finish()?;
        Ok(())
    }
}
