use crate::error::ServerError;
use chrono::NaiveDate;
use rusqlite::{Row, Transaction, types::Type};
use sea_query::{Expr, IdenStatic, Query, SqliteQueryBuilder, enum_def};
use sea_query_rusqlite::RusqliteBinder;
use serde::{Deserialize, Serialize};
use serde_json::{from_str, to_string};

/// SQLite's extended result code for a UNIQUE-constraint violation.
const SQLITE_CONSTRAINT_UNIQUE: i32 = 2067;

/// Turns a UNIQUE violation on the `video_i0` index (`video.link`) into a
/// typed conflict, so callers do not have to pre-check with a SELECT.
///
/// Every other rusqlite failure keeps propagating as `ServerError::Rusqlite`.
fn map_link_conflict(error: rusqlite::Error, link: &str) -> ServerError {
    if let rusqlite::Error::SqliteFailure(code, _) = &error {
        if code.code == rusqlite::ErrorCode::ConstraintViolation
            && code.extended_code == SQLITE_CONSTRAINT_UNIQUE
        {
            return ServerError::Conflict(format!("video link already exists: {link}"));
        }
    }

    ServerError::Rusqlite(error)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[enum_def]
pub struct Video {
    pub id: i64,
    pub date: NaiveDate,
    pub link: String,
    pub title: String,
    pub tags: Vec<String>,
    pub duration: String,
}

impl TryFrom<&Row<'_>> for Video {
    type Error = rusqlite::Error;

    fn try_from(value: &Row<'_>) -> Result<Self, Self::Error> {
        let tags_json: String = value.get(VideoIden::Tags.as_str())?;
        let tags: Vec<String> = from_str(&tags_json).map_err(|err| {
            rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(err))
        })?;

        let date_str: String = value.get(VideoIden::Date.as_str())?;
        let date = NaiveDate::parse_from_str(&date_str, "%Y-%m-%d").map_err(|err| {
            rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(err))
        })?;

        Ok(Self {
            id: value.get(VideoIden::Id.as_str())?,
            date,
            link: value.get(VideoIden::Link.as_str())?,
            title: value.get(VideoIden::Title.as_str())?,
            tags,
            duration: value.get(VideoIden::Duration.as_str())?,
        })
    }
}

impl Video {
    pub fn insert(&mut self, transaction: &Transaction) -> Result<(), ServerError> {
        let tags_json = to_string(&self.tags)?;
        let (query, values) = Query::insert()
            .into_table(VideoIden::Table)
            .columns([
                VideoIden::Date,
                VideoIden::Link,
                VideoIden::Title,
                VideoIden::Tags,
                VideoIden::Duration,
            ])
            .values([
                self.date.format("%Y-%m-%d").to_string().into(),
                self.link.clone().into(),
                self.title.clone().into(),
                tags_json.into(),
                self.duration.clone().into(),
            ])?
            .build_rusqlite(SqliteQueryBuilder);

        transaction
            .execute(&query, &*values.as_params())
            .map_err(|err| map_link_conflict(err, &self.link))?;

        self.id = transaction.last_insert_rowid();

        Ok(())
    }

    pub fn all(transaction: &Transaction) -> Result<Vec<Self>, ServerError> {
        let (query, values) = Query::select()
            .columns([
                VideoIden::Id,
                VideoIden::Date,
                VideoIden::Link,
                VideoIden::Title,
                VideoIden::Tags,
                VideoIden::Duration,
            ])
            .from(VideoIden::Table)
            .build_rusqlite(SqliteQueryBuilder);

        let mut statement = transaction.prepare(&query)?;
        let videos = statement
            .query_and_then(&*values.as_params(), |row| Video::try_from(row))?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(videos)
    }

    /// Looks a video up by its YouTube code.
    ///
    /// The web handlers no longer pre-check with this (the unique index raises
    /// a typed conflict), so outside tests it is currently unused.
    #[allow(dead_code)]
    pub fn by_link(link: &str, transaction: &Transaction) -> Result<Option<Self>, ServerError> {
        let (query, values) = Query::select()
            .columns([
                VideoIden::Id,
                VideoIden::Date,
                VideoIden::Link,
                VideoIden::Title,
                VideoIden::Tags,
                VideoIden::Duration,
            ])
            .from(VideoIden::Table)
            .and_where(Expr::col(VideoIden::Link).eq(link))
            .build_rusqlite(SqliteQueryBuilder);

        let mut statement = transaction.prepare(&query)?;
        let video = statement
            .query_and_then(&*values.as_params(), |row| Video::try_from(row))?
            .next();

        Ok(video.transpose()?)
    }

    pub fn by_id(id: i64, transaction: &Transaction) -> Result<Option<Self>, ServerError> {
        let (query, values) = Query::select()
            .columns([
                VideoIden::Id,
                VideoIden::Date,
                VideoIden::Link,
                VideoIden::Title,
                VideoIden::Tags,
                VideoIden::Duration,
            ])
            .from(VideoIden::Table)
            .and_where(Expr::col(VideoIden::Id).eq(id))
            .build_rusqlite(SqliteQueryBuilder);

        let mut statement = transaction.prepare(&query)?;
        let video = statement
            .query_and_then(&*values.as_params(), |row| Video::try_from(row))?
            .next();

        Ok(video.transpose()?)
    }

    pub fn delete(&self, transaction: &Transaction) -> Result<usize, ServerError> {
        let (query, values) = Query::delete()
            .from_table(VideoIden::Table)
            .and_where(Expr::col(VideoIden::Id).eq(self.id))
            .build_rusqlite(SqliteQueryBuilder);

        let affected = transaction.execute(&query, &*values.as_params())?;
        Ok(affected as usize)
    }

    pub fn update(&self, transaction: &Transaction) -> Result<usize, ServerError> {
        let tags_json = to_string(&self.tags)?;

        let (query, values) = Query::update()
            .table(VideoIden::Table)
            .values([
                (VideoIden::Link, self.link.clone().into()),
                (
                    VideoIden::Date,
                    self.date.format("%Y-%m-%d").to_string().into(),
                ),
                (VideoIden::Title, self.title.clone().into()),
                (VideoIden::Tags, tags_json.into()),
                (VideoIden::Duration, self.duration.clone().into()),
            ])
            .and_where(Expr::col(VideoIden::Id).eq(self.id))
            .build_rusqlite(SqliteQueryBuilder);
        let affected = transaction
            .execute(&query, &*values.as_params())
            .map_err(|err| map_link_conflict(err, &self.link))?;
        Ok(affected as usize)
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

    #[test]
    fn insert_and_find() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let mut video = Video {
            id: 0,
            date: NaiveDate::from_ymd_opt(2020, 3, 8).expect("valid date"),
            link: "video_link".into(),
            title: "Some title".into(),
            tags: vec!["tag1".into(), "tag2".into()],
            duration: "00:10:00".into(),
        };

        let tran = conn.transaction()?;
        video.insert(&tran)?;
        let id = video.id;
        tran.commit()?;

        let tran = conn.transaction()?;
        let fetched = Video::by_link(&video.link, &tran)?.expect("video");
        let fetched_by_id = Video::by_id(id, &tran)?.expect("video");
        assert_eq!(id, fetched.id);
        assert_eq!(id, fetched_by_id.id);
        assert_eq!(video.link, fetched_by_id.link);
        assert_eq!(video.title, fetched.title);
        assert_eq!(video.title, fetched_by_id.title);
        assert_eq!(video.tags, fetched.tags);
        assert_eq!(video.tags, fetched_by_id.tags);
        assert_eq!(video.date, fetched.date);
        assert_eq!(video.date, fetched_by_id.date);
        tran.finish()?;

        Ok(())
    }

    #[test]
    fn list_delete_and_update() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let mut first = Video {
            id: 0,
            date: NaiveDate::from_ymd_opt(2020, 3, 8).expect("valid date"),
            link: "first".into(),
            title: "First".into(),
            tags: vec!["a".into()],
            duration: "00:01:00".into(),
        };
        let mut second = Video {
            id: 0,
            date: NaiveDate::from_ymd_opt(2020, 4, 1).expect("valid date"),
            link: "second".into(),
            title: "Second".into(),
            tags: vec!["b".into()],
            duration: "00:02:00".into(),
        };

        let tran = conn.transaction()?;
        first.insert(&tran)?;
        second.insert(&tran)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let mut all = Video::all(&tran)?;
        all.sort_by_key(|v| v.link.clone());
        assert_eq!(all.len(), 2);
        tran.finish()?;

        let tran = conn.transaction()?;
        first.title = String::from("First Updated");
        first.tags = vec![String::from("x")];
        first.duration = String::from("00:03:00");
        first.date = NaiveDate::from_ymd_opt(2020, 5, 1).expect("valid date");
        let updated = first.update(&tran)?;
        assert_eq!(updated, 1);
        tran.commit()?;

        let tran = conn.transaction()?;
        let fetched = Video::by_link("first", &tran)?.expect("video");
        assert_eq!(fetched.tags, vec!["x".to_string()]);
        assert_eq!(fetched.date, first.date);
        assert_eq!(fetched.title, first.title);
        assert_eq!(fetched.duration, first.duration);
        tran.finish()?;

        let tran = conn.transaction()?;
        let deleted = second.delete(&tran)?;
        assert_eq!(deleted, 1);
        tran.commit()?;

        let tran = conn.transaction()?;
        let all = Video::all(&tran)?;
        assert_eq!(all.len(), 1);
        tran.finish()?;

        Ok(())
    }

    #[test]
    fn update_can_rename_link() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let mut video = Video {
            id: 0,
            date: NaiveDate::from_ymd_opt(2020, 3, 8).expect("valid date"),
            link: "old_code".into(),
            title: "Title".into(),
            tags: vec![],
            duration: "00:10:00".into(),
        };

        let tran = conn.transaction()?;
        video.insert(&tran)?;
        tran.commit()?;

        // Correcting a stale video code must persist, because the metadata
        // refetch depends on the stored code being the one that was fetched.
        let tran = conn.transaction()?;
        let mut fetched = Video::by_id(video.id, &tran)?.expect("video");
        fetched.link = "new_code".into();
        assert_eq!(fetched.update(&tran)?, 1);
        tran.commit()?;

        let tran = conn.transaction()?;
        assert!(Video::by_link("old_code", &tran)?.is_none());
        let renamed = Video::by_link("new_code", &tran)?.expect("video");
        assert_eq!(renamed.id, video.id);
        tran.finish()?;

        Ok(())
    }

    #[test]
    fn duplicate_insert_does_not_abort_transaction() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;

        let video = |link: &str| Video {
            id: 0,
            date: NaiveDate::from_ymd_opt(2020, 3, 8).expect("valid date"),
            link: link.into(),
            title: link.into(),
            tags: vec![],
            duration: "00:00:00".into(),
        };

        let tran = conn.transaction()?;
        let mut first = video("dup");
        first.insert(&tran)?;

        // A duplicate link must fail as a typed conflict without poisoning the
        // batch transaction.
        let mut duplicate = video("dup");
        assert!(matches!(
            duplicate.insert(&tran),
            Err(ServerError::Conflict(_))
        ));

        let mut third = video("unique");
        third.insert(&tran)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let count: i64 = tran.query_row("SELECT COUNT(*) FROM video", [], |row| row.get(0))?;
        assert_eq!(count, 2);
        tran.finish()?;

        Ok(())
    }

    #[test]
    fn update_onto_an_existing_link_conflicts_and_commits_nothing() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;

        let video = |link: &str| Video {
            id: 0,
            date: NaiveDate::from_ymd_opt(2020, 3, 8).expect("valid date"),
            link: link.into(),
            title: link.into(),
            tags: vec![],
            duration: "00:00:00".into(),
        };

        let mut first = video("taken");
        let mut second = video("free");
        let tran = conn.transaction()?;
        first.insert(&tran)?;
        second.insert(&tran)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let mut fetched = Video::by_id(second.id, &tran)?.expect("video");
        fetched.link = first.link.clone();
        assert!(matches!(
            fetched.update(&tran),
            Err(ServerError::Conflict(_))
        ));
        // The failed UPDATE did not poison the transaction; committing it must
        // still leave both rows on their original links.
        tran.commit()?;

        let tran = conn.transaction()?;
        let first_after = Video::by_id(first.id, &tran)?.expect("video");
        let second_after = Video::by_id(second.id, &tran)?.expect("video");
        assert_eq!(first_after.link, "taken");
        assert_eq!(second_after.link, "free");
        tran.finish()?;

        Ok(())
    }
}
