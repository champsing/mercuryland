use crate::audit::Category;
use crate::error::ServerError;
use crate::webpage::{auth, run_blocking};
use actix_web::{HttpRequest, HttpResponse, Responder, get, web};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::Value;
use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Seek, SeekFrom};
use std::path::Path;

/// Environment variable holding the audit log directory.
const AUDIT_LOG_DIR_ENV: &str = "AUDIT_LOG_DIR";
/// Default audit log directory, relative to the working directory.
const DEFAULT_AUDIT_DIR: &str = "logs";
/// Default page size when `limit` is omitted.
const DEFAULT_LIMIT: usize = 100;
/// Maximum accepted page size.
const MAX_LIMIT: usize = 500;
/// Only the tail of a log file is considered, to bound a single request.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct Query {
    pub date: Option<String>,
    pub category: Option<String>,
    pub actor: Option<String>,
    pub action: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

#[get("/api/audit/list")]
pub async fn handler(
    req: HttpRequest,
    query: web::Query<Query>,
) -> Result<impl Responder, ServerError> {
    if !auth::extract_and_verify(&req) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let date = match query.date.as_deref() {
        Some(raw) => match NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
            Ok(date) => date,
            Err(_) => return Ok(HttpResponse::BadRequest().finish()),
        },
        None => utc8_now().date_naive(),
    };

    let categories = match query.category.as_deref() {
        Some(stem) => match Category::from_stem(stem) {
            Some(category) => vec![category],
            None => return Ok(HttpResponse::BadRequest().finish()),
        },
        None => Category::ALL.to_vec(),
    };

    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let offset = query.offset.unwrap_or(0);
    let actor = query.actor.clone();
    let action = query.action.clone();

    let dir = env::var(AUDIT_LOG_DIR_ENV).unwrap_or_else(|_| String::from(DEFAULT_AUDIT_DIR));

    let (rows, total) = run_blocking(move || {
        read_audit(
            Path::new(&dir),
            date,
            &categories,
            actor.as_deref(),
            action.as_deref(),
            limit,
            offset,
        )
    })
    .await?;

    Ok(HttpResponse::Ok()
        .insert_header(("X-Total-Count", total.to_string()))
        .json(rows))
}

fn utc8_now() -> DateTime<FixedOffset> {
    Utc::now().with_timezone(&FixedOffset::east_opt(8 * 3600).expect("UTC+8 is a valid offset"))
}

/// Read and merge the requested categories' daily files for `date`, applying
/// filters, newest-first ordering, and pagination.
///
/// `limit` and `offset` are applied after filtering and counting, so the
/// returned total is the full filtered count.
fn read_audit(
    dir: &Path,
    date: NaiveDate,
    categories: &[Category],
    actor: Option<&str>,
    action: Option<&str>,
    limit: usize,
    offset: usize,
) -> Result<(Vec<Value>, usize), ServerError> {
    let actor = actor.map(str::to_lowercase);
    let action = action.map(str::to_lowercase);
    let mut rows = Vec::new();

    for &category in categories {
        let path = dir.join(format!(
            "{}-{}.log",
            category.file_stem(),
            date.format("%Y-%m-%d")
        ));
        match File::open(&path) {
            Ok(file) => read_file(file, &path, actor.as_deref(), action.as_deref(), &mut rows)?,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }
    }

    rows.sort_by(|a, b| time_of(b).cmp(time_of(a)));
    let total = rows.len();
    let page = rows.into_iter().skip(offset).take(limit).collect();
    Ok((page, total))
}

/// Parse one log file, appending matching records to `rows`.
///
/// Files larger than [`MAX_FILE_BYTES`] are read from the tail only; the first
/// line of such a read is a partial line and is discarded.
fn read_file(
    file: File,
    path: &Path,
    actor: Option<&str>,
    action: Option<&str>,
    rows: &mut Vec<Value>,
) -> Result<(), ServerError> {
    let len = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    let mut skip_partial = false;

    if len > MAX_FILE_BYTES {
        reader.seek(SeekFrom::Start(len - MAX_FILE_BYTES))?;
        skip_partial = true;
    }

    let mut buffer = String::new();
    loop {
        buffer.clear();
        if reader.read_line(&mut buffer)? == 0 {
            break;
        }
        if skip_partial {
            skip_partial = false;
            continue;
        }

        let line = buffer.trim();
        if line.is_empty() {
            continue;
        }

        let value: Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(err) => {
                log::warn!("skipping malformed audit line in {}: {err}", path.display());
                continue;
            }
        };

        if matches_filters(&value, actor, action) {
            rows.push(value);
        }
    }

    Ok(())
}

fn matches_filters(value: &Value, actor: Option<&str>, action: Option<&str>) -> bool {
    if let Some(needle) = actor {
        let kind = value["actor"]["kind"].as_str().unwrap_or_default();
        let id = value["actor"]["id"].as_str().unwrap_or_default();
        if !kind.to_lowercase().contains(needle) && !id.to_lowercase().contains(needle) {
            return false;
        }
    }

    if let Some(needle) = action {
        let action = value["action"].as_str().unwrap_or_default();
        if !action.to_lowercase().contains(needle) {
            return false;
        }
    }

    true
}

fn time_of(value: &Value) -> &str {
    value["time"].as_str().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const DATE: &str = "2026-11-30";

    fn date() -> NaiveDate {
        NaiveDate::parse_from_str(DATE, "%Y-%m-%d").expect("valid fixed test date")
    }

    fn record(time: &str, category: &str, kind: &str, id: &str, action: &str) -> String {
        serde_json::json!({
            "schema": 1,
            "time": time,
            "category": category,
            "actor": { "kind": kind, "id": id },
            "action": action,
        })
        .to_string()
    }

    fn write_log(dir: &Path, stem: &str, lines: &[String]) {
        let path = dir.join(format!("{stem}-{DATE}.log"));
        fs::write(path, lines.join("\n") + "\n").unwrap();
    }

    #[test]
    fn filters_category_and_sorts_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        write_log(
            dir.path(),
            "penalty",
            &[
                record(
                    "2026-11-30T10:00:00+08:00",
                    "penalty",
                    "admin",
                    "1",
                    "create",
                ),
                record(
                    "2026-11-30T12:00:00+08:00",
                    "penalty",
                    "admin",
                    "1",
                    "create",
                ),
                record(
                    "2026-11-30T11:00:00+08:00",
                    "penalty",
                    "admin",
                    "1",
                    "create",
                ),
            ],
        );
        write_log(
            dir.path(),
            "coin",
            &[record(
                "2026-11-30T13:00:00+08:00",
                "coin",
                "youtube",
                "abc",
                "award",
            )],
        );

        let (rows, total) =
            read_audit(dir.path(), date(), &[Category::Penalty], None, None, 100, 0).unwrap();

        assert_eq!(total, 3);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|row| row["category"] == "penalty"));
        assert_eq!(time_of(&rows[0]), "2026-11-30T12:00:00+08:00");
        assert_eq!(time_of(&rows[1]), "2026-11-30T11:00:00+08:00");
        assert_eq!(time_of(&rows[2]), "2026-11-30T10:00:00+08:00");
    }

    #[test]
    fn filters_actor_and_action_case_insensitively() {
        let dir = tempfile::tempdir().unwrap();
        write_log(
            dir.path(),
            "penalty",
            &[
                record(
                    "2026-11-30T10:00:00+08:00",
                    "penalty",
                    "admin",
                    "7",
                    "create",
                ),
                record(
                    "2026-11-30T11:00:00+08:00",
                    "penalty",
                    "discord",
                    "42",
                    "update",
                ),
                record(
                    "2026-11-30T12:00:00+08:00",
                    "penalty",
                    "admin",
                    "99",
                    "delete",
                ),
            ],
        );

        let (rows, total) = read_audit(
            dir.path(),
            date(),
            &[Category::Penalty],
            Some("ADMIN"),
            Some("CRE"),
            100,
            0,
        )
        .unwrap();
        assert_eq!(total, 1);
        assert_eq!(rows[0]["actor"]["id"], "7");

        let (rows, total) = read_audit(
            dir.path(),
            date(),
            &[Category::Penalty],
            Some("42"),
            None,
            100,
            0,
        )
        .unwrap();
        assert_eq!(total, 1);
        assert_eq!(rows[0]["action"], "update");
    }

    #[test]
    fn paginates_and_reports_total_before_slicing() {
        let dir = tempfile::tempdir().unwrap();
        write_log(
            dir.path(),
            "penalty",
            &[
                record(
                    "2026-11-30T10:00:00+08:00",
                    "penalty",
                    "admin",
                    "1",
                    "create",
                ),
                record(
                    "2026-11-30T11:00:00+08:00",
                    "penalty",
                    "admin",
                    "1",
                    "create",
                ),
                record(
                    "2026-11-30T12:00:00+08:00",
                    "penalty",
                    "admin",
                    "1",
                    "create",
                ),
                record(
                    "2026-11-30T13:00:00+08:00",
                    "penalty",
                    "admin",
                    "1",
                    "create",
                ),
                record(
                    "2026-11-30T14:00:00+08:00",
                    "penalty",
                    "admin",
                    "1",
                    "create",
                ),
            ],
        );

        let (rows, total) =
            read_audit(dir.path(), date(), &[Category::Penalty], None, None, 2, 1).unwrap();

        assert_eq!(total, 5);
        assert_eq!(rows.len(), 2);
        assert_eq!(time_of(&rows[0]), "2026-11-30T13:00:00+08:00");
        assert_eq!(time_of(&rows[1]), "2026-11-30T12:00:00+08:00");
    }

    #[test]
    fn skips_malformed_lines() {
        let dir = tempfile::tempdir().unwrap();
        write_log(
            dir.path(),
            "penalty",
            &[
                record(
                    "2026-11-30T10:00:00+08:00",
                    "penalty",
                    "admin",
                    "1",
                    "create",
                ),
                "{ not json".to_string(),
                record(
                    "2026-11-30T11:00:00+08:00",
                    "penalty",
                    "admin",
                    "1",
                    "create",
                ),
            ],
        );

        let (rows, total) =
            read_audit(dir.path(), date(), &[Category::Penalty], None, None, 100, 0).unwrap();

        assert_eq!(total, 2);
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn missing_file_yields_empty_result() {
        let dir = tempfile::tempdir().unwrap();

        let (rows, total) =
            read_audit(dir.path(), date(), &Category::ALL, None, None, 100, 0).unwrap();

        assert_eq!(total, 0);
        assert!(rows.is_empty());
    }

    #[test]
    fn category_from_stem_round_trips() {
        for category in Category::ALL {
            assert_eq!(Category::from_stem(category.file_stem()), Some(category));
        }
        assert_eq!(Category::from_stem("unknown"), None);
    }
}
