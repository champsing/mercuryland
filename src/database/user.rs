use crate::error::ServerError;
use chrono::{DateTime, Utc};
use rusqlite::{Row, Transaction};
use sea_query::{Expr, IdenStatic, Query, SqliteQueryBuilder, enum_def};
use sea_query_rusqlite::RusqliteBinder;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone)]
#[enum_def]
pub struct User {
    pub id: i64,
    pub youtube: String,
    pub discord: Option<u64>,
    pub coin: i64,
    pub display: String,
    pub updated_at: DateTime<Utc>,
    /// YouTube 頻道頭像網址；綁定時或聊天室監聽器寫入，可為 NULL。
    pub youtube_thumbnail: Option<String>,
    /// 監聽器最後一次看到該使用者以會員身分留言的時間；可為 NULL。
    pub sponsor_seen_at: Option<DateTime<Utc>>,
}

impl PartialEq for User {
    fn eq(&self, other: &Self) -> bool {
        self.youtube == other.youtube
    }
}

impl Eq for User {}

impl TryFrom<&Row<'_>> for User {
    type Error = rusqlite::Error;

    fn try_from(value: &Row<'_>) -> Result<Self, Self::Error> {
        Ok(Self {
            id: value.get(UserIden::Id.as_str())?,
            youtube: value.get(UserIden::Youtube.as_str())?,
            discord: value.get(UserIden::Discord.as_str())?,
            coin: value.get(UserIden::Coin.as_str())?,
            display: value.get(UserIden::Display.as_str())?,
            updated_at: value.get(UserIden::UpdatedAt.as_str())?,
            youtube_thumbnail: value.get(UserIden::YoutubeThumbnail.as_str())?,
            sponsor_seen_at: value.get(UserIden::SponsorSeenAt.as_str())?,
        })
    }
}

impl User {
    pub fn insert(&mut self, transaction: &Transaction) -> Result<(), ServerError> {
        let (query, values) = Query::insert()
            .into_table(UserIden::Table)
            .columns([
                UserIden::Youtube,
                UserIden::Discord,
                UserIden::Coin,
                UserIden::Display,
                UserIden::UpdatedAt,
                UserIden::YoutubeThumbnail,
                UserIden::SponsorSeenAt,
            ])
            .values([
                self.youtube.clone().into(),
                self.discord.into(),
                self.coin.into(),
                self.display.clone().into(),
                self.updated_at.into(),
                self.youtube_thumbnail.clone().into(),
                self.sponsor_seen_at.into(),
            ])?
            .build_rusqlite(SqliteQueryBuilder);
        transaction.execute(&query, &*values.as_params())?;
        self.id = transaction.last_insert_rowid();

        Ok(())
    }

    pub fn by_youtube(
        id: impl Into<String>,
        transaction: &Transaction,
    ) -> Result<Option<Self>, ServerError> {
        let (query, values) = Query::select()
            .columns([
                UserIden::Id,
                UserIden::Youtube,
                UserIden::Discord,
                UserIden::Coin,
                UserIden::Display,
                UserIden::UpdatedAt,
                UserIden::YoutubeThumbnail,
                UserIden::SponsorSeenAt,
            ])
            .from(UserIden::Table)
            .and_where(Expr::col(UserIden::Youtube).eq(id.into()))
            .build_rusqlite(SqliteQueryBuilder);

        let mut statement = transaction.prepare(&query)?;
        let value = statement
            .query_and_then(&*values.as_params(), |row| User::try_from(row))?
            .next();

        Ok(value.transpose()?)
    }

    pub fn by_discord(
        id: impl Into<String>,
        transaction: &Transaction,
    ) -> Result<Option<Self>, ServerError> {
        let id_str = id.into();
        let discord_id = id_str
            .parse::<u64>()
            .map_err(|_| ServerError::Internal(format!("Invalid discord id: '{}'", id_str)))?;

        let (query, values) = Query::select()
            .columns([
                UserIden::Id,
                UserIden::Youtube,
                UserIden::Discord,
                UserIden::Coin,
                UserIden::Display,
                UserIden::UpdatedAt,
                UserIden::YoutubeThumbnail,
                UserIden::SponsorSeenAt,
            ])
            .from(UserIden::Table)
            .and_where(Expr::col(UserIden::Discord).eq(discord_id))
            .build_rusqlite(SqliteQueryBuilder);

        let mut statement = transaction.prepare(&query)?;
        let value = statement
            .query_and_then(&*values.as_params(), |row| User::try_from(row))?
            .next();

        Ok(value.transpose()?)
    }

    pub fn all(transaction: &Transaction) -> Result<Vec<Self>, ServerError> {
        let (query, values) = Query::select()
            .columns([
                UserIden::Id,
                UserIden::Youtube,
                UserIden::Discord,
                UserIden::Coin,
                UserIden::Display,
                UserIden::UpdatedAt,
                UserIden::YoutubeThumbnail,
                UserIden::SponsorSeenAt,
            ])
            .from(UserIden::Table)
            .build_rusqlite(SqliteQueryBuilder);

        let mut statement = transaction.prepare(&query)?;
        let value = statement
            .query_and_then(&*values.as_params(), |row| User::try_from(row))?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(value)
    }

    pub fn update(&self, transaction: &Transaction) -> Result<(), ServerError> {
        let (query, values) = Query::update()
            .table(UserIden::Table)
            .values([
                (UserIden::Youtube, self.youtube.clone().into()),
                (UserIden::Discord, self.discord.into()),
                (UserIden::Display, self.display.clone().into()),
                (UserIden::UpdatedAt, self.updated_at.into()),
                (UserIden::Coin, self.coin.into()),
                (
                    UserIden::YoutubeThumbnail,
                    self.youtube_thumbnail.clone().into(),
                ),
                (UserIden::SponsorSeenAt, self.sponsor_seen_at.into()),
            ])
            .and_where(Expr::col(UserIden::Id).eq(self.id))
            .build_rusqlite(SqliteQueryBuilder);
        transaction.execute(&query, &*values.as_params())?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database;
    use rusqlite::Connection;

    #[test]
    fn insert() -> Result<(), ServerError> {
        let mut conn = Connection::open_in_memory()?;
        let tran = conn.transaction()?;
        database::migration::run_migration(&tran)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let mut user = User {
            id: 0,
            youtube: String::from("test_id"),
            discord: None,
            coin: 0,
            display: String::from("test_user_1"),
            updated_at: Utc::now(),
            youtube_thumbnail: None,
            sponsor_seen_at: None,
        };
        user.insert(&tran)?;
        assert_eq!(user.id, 1, "insert must populate the autoincrement id");
        tran.commit()?;

        Ok(())
    }

    #[test]
    fn update() -> Result<(), ServerError> {
        let mut conn = Connection::open_in_memory()?;
        let tran = conn.transaction()?;
        database::migration::run_migration(&tran)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let mut u = User {
            id: 1,
            youtube: String::from("test_id"),
            discord: Some(123456),
            coin: 0,
            display: String::from("test_user_1"),
            updated_at: Utc::now(),
            youtube_thumbnail: None,
            sponsor_seen_at: None,
        };
        u.insert(&tran)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let u0 = User::by_youtube(u.youtube.clone(), &tran)?.expect("no value");
        let u1 = User::by_discord("123456".to_string(), &tran)?.expect("no value");
        assert_eq!(u.coin, u0.coin);
        assert_eq!(u.display, u0.display);
        assert_eq!(u.updated_at, u0.updated_at);
        assert_eq!(u.coin, u1.coin);
        assert_eq!(u.display, u1.display);
        assert_eq!(u.updated_at, u1.updated_at);
        tran.finish()?;

        let tran = conn.transaction()?;
        u.coin = 10;
        u.display = String::from("test_user_2");
        u.updated_at = Utc::now();
        u.update(&tran)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let u1 = User::by_youtube(u.youtube.clone(), &tran)?.expect("no value");
        assert_eq!(u.coin, u1.coin);
        assert_eq!(u.display, u1.display);
        assert_eq!(u.updated_at, u1.updated_at);
        tran.finish()?;

        Ok(())
    }
}
