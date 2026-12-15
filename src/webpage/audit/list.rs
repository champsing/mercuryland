use crate::audit::Category;
use crate::error::ServerError;
use crate::webpage::{auth, run_blocking};
use actix_web::{HttpRequest, HttpResponse, Responder, get, web};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use flate2::read::GzDecoder;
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

/// Maximum inclusive span accepted for a range query, in days.
const MAX_RANGE_DAYS: i64 = 366;

#[derive(Debug, Deserialize)]
pub struct Query {
    /// Single-day selector, kept for backward compatibility.
    pub date: Option<String>,
    /// Inclusive range start (`YYYY-MM-DD`).
    pub from: Option<String>,
    /// Inclusive range end (`YYYY-MM-DD`).
    pub to: Option<String>,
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
    if auth::extract_admin_claims(&req).is_none() {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let today = utc8_now().date_naive();
    let (from, to) = match resolve_range(
        query.date.as_deref(),
        query.from.as_deref(),
        query.to.as_deref(),
        today,
    ) {
        Ok(range) => range,
        Err(()) => return Ok(HttpResponse::BadRequest().finish()),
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
            from,
            to,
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

fn parse_date(raw: &str) -> Result<NaiveDate, ()> {
    NaiveDate::parse_from_str(raw, "%Y-%m-%d").map_err(|_| ())
}

/// Resolve the inclusive date range from the `date`, `from`, and `to` params.
///
/// A lone `date` selects that single day. Otherwise each bound falls back to
/// `date` when present, then to `today`. Rejects unparsable dates, `from > to`,
/// and spans longer than [`MAX_RANGE_DAYS`] days.
fn resolve_range(
    date: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
    today: NaiveDate,
) -> Result<(NaiveDate, NaiveDate), ()> {
    let date = match date {
        Some(raw) => Some(parse_date(raw)?),
        None => None,
    };
    let from = match from {
        Some(raw) => parse_date(raw)?,
        None => date.unwrap_or(today),
    };
    let to = match to {
        Some(raw) => parse_date(raw)?,
        None => date.unwrap_or(today),
    };

    if from > to {
        return Err(());
    }
    if to.signed_duration_since(from).num_days() + 1 > MAX_RANGE_DAYS {
        return Err(());
    }

    Ok((from, to))
}

/// Read and merge the requested categories' daily files for the inclusive
/// `from..=to` range, applying filters, newest-first ordering, and pagination.
///
/// Days are visited newest-first. `limit` and `offset` are applied after
/// filtering and counting, so the returned total is the full filtered count.
fn read_audit(
    dir: &Path,
    from: NaiveDate,
    to: NaiveDate,
    categories: &[Category],
    actor: Option<&str>,
    action: Option<&str>,
    limit: usize,
    offset: usize,
) -> Result<(Vec<Value>, usize), ServerError> {
    let actor = actor.map(str::to_lowercase);
    let action = action.map(str::to_lowercase);
    let mut rows = Vec::new();

    let mut date = to;
    loop {
        for &category in categories {
            read_day(
                dir,
                category,
                date,
                actor.as_deref(),
                action.as_deref(),
                &mut rows,
            )?;
        }
        if date == from {
            break;
        }
        date = date.pred_opt().expect("from <= to guarantees a date");
    }

    rows.sort_by(|a, b| time_of(b).cmp(time_of(a)));
    let total = rows.len();
    let page = rows.into_iter().skip(offset).take(limit).collect();
    Ok((page, total))
}

/// Read one category's file for `date`, preferring the plain `.log` and falling
/// back to `.log.gz`. Missing files are ignored.
fn read_day(
    dir: &Path,
    category: Category,
    date: NaiveDate,
    actor: Option<&str>,
    action: Option<&str>,
    rows: &mut Vec<Value>,
) -> Result<(), ServerError> {
    let base = format!("{}-{}", category.file_stem(), date.format("%Y-%m-%d"));
    let path = dir.join(format!("{base}.log"));

    match File::open(&path) {
        Ok(file) => return read_plain(file, &path, actor, action, rows),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }

    let path = dir.join(format!("{base}.log.gz"));
    match File::open(&path) {
        Ok(file) => {
            read_gzip(file, &path, actor, action, rows);
            Ok(())
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

/// Parse one plain log file, appending matching records to `rows`.
///
/// Files larger than [`MAX_FILE_BYTES`] are read from the tail only; the first
/// line of such a read is a partial line and is discarded.
fn read_plain(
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

        push_line(&buffer, path, actor, action, rows);
    }

    Ok(())
}

/// Decompress and parse a `.log.gz` file from the start (no tail limit).
///
/// A corrupt or partially-written archive is logged and skipped; one bad file
/// must not fail the whole viewer request.
fn read_gzip(
    file: File,
    path: &Path,
    actor: Option<&str>,
    action: Option<&str>,
    rows: &mut Vec<Value>,
) {
    let mut reader = BufReader::new(GzDecoder::new(file));

    let mut buffer = String::new();
    loop {
        buffer.clear();
        match reader.read_line(&mut buffer) {
            Ok(0) => break,
            Ok(_) => push_line(&buffer, path, actor, action, rows),
            Err(err) => {
                log::warn!("skipping unreadable audit log {}: {err}", path.display());
                break;
            }
        }
    }
}

/// Parse one JSONL line and push it when it matches the filters.
fn push_line(
    buffer: &str,
    path: &Path,
    actor: Option<&str>,
    action: Option<&str>,
    rows: &mut Vec<Value>,
) {
    let line = buffer.trim();
    if line.is_empty() {
        return;
    }

    let value: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(err) => {
            log::warn!("skipping malformed audit line in {}: {err}", path.display());
            return;
        }
    };

    if matches_filters(&value, actor, action) {
        rows.push(value);
    }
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

    fn write_log_on(dir: &Path, stem: &str, date: &str, lines: &[String]) {
        let path = dir.join(format!("{stem}-{date}.log"));
        fs::write(path, lines.join("\n") + "\n").unwrap();
    }

    fn write_gz_log(dir: &Path, stem: &str, date: &str, lines: &[String]) {
        use flate2::Compression;
        use flate2::write::GzEncoder;
        use std::io::Write as _;

        let path = dir.join(format!("{stem}-{date}.log.gz"));
        let file = fs::File::create(path).unwrap();
        let mut encoder = GzEncoder::new(file, Compression::default());
        encoder
            .write_all((lines.join("\n") + "\n").as_bytes())
            .unwrap();
        encoder.finish().unwrap();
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

        let (rows, total) = read_audit(
            dir.path(),
            date(),
            date(),
            &[Category::Penalty],
            None,
            None,
            100,
            0,
        )
        .unwrap();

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

        let (rows, total) = read_audit(
            dir.path(),
            date(),
            date(),
            &[Category::Penalty],
            None,
            None,
            2,
            1,
        )
        .unwrap();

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

        let (rows, total) = read_audit(
            dir.path(),
            date(),
            date(),
            &[Category::Penalty],
            None,
            None,
            100,
            0,
        )
        .unwrap();

        assert_eq!(total, 2);
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn missing_file_yields_empty_result() {
        let dir = tempfile::tempdir().unwrap();

        let (rows, total) = read_audit(
            dir.path(),
            date(),
            date(),
            &Category::ALL,
            None,
            None,
            100,
            0,
        )
        .unwrap();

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

    #[test]
    fn reads_a_multi_day_range_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        for (date, hour) in [
            ("2026-11-28", "10"),
            ("2026-11-29", "11"),
            ("2026-11-30", "12"),
        ] {
            write_log_on(
                dir.path(),
                "penalty",
                date,
                &[record(
                    &format!("{date}T{hour}:00:00+08:00"),
                    "penalty",
                    "admin",
                    "1",
                    "create",
                )],
            );
        }
        // A day outside the range must not be included.
        write_log_on(
            dir.path(),
            "penalty",
            "2026-11-27",
            &[record(
                "2026-11-27T09:00:00+08:00",
                "penalty",
                "admin",
                "1",
                "create",
            )],
        );

        let from = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        let to = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let (rows, total) = read_audit(
            dir.path(),
            from,
            to,
            &[Category::Penalty],
            None,
            None,
            100,
            0,
        )
        .unwrap();

        assert_eq!(total, 3);
        assert_eq!(time_of(&rows[0]), "2026-11-30T12:00:00+08:00");
        assert_eq!(time_of(&rows[1]), "2026-11-29T11:00:00+08:00");
        assert_eq!(time_of(&rows[2]), "2026-11-28T10:00:00+08:00");
    }

    #[test]
    fn resolve_range_keeps_single_day_date_compatibility() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
        assert_eq!(
            resolve_range(Some(DATE), None, None, today),
            Ok((date(), date()))
        );
        // A lone `date` plus one explicit bound still fills the other from `date`.
        assert_eq!(
            resolve_range(Some(DATE), None, Some("2026-12-02"), today),
            Ok((date(), NaiveDate::from_ymd_opt(2026, 12, 2).unwrap()))
        );
        // No params means today.
        assert_eq!(resolve_range(None, None, None, today), Ok((today, today)));
    }

    #[test]
    fn resolve_range_rejects_invalid_inverted_and_oversized_spans() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
        assert!(resolve_range(Some("not-a-date"), None, None, today).is_err());
        assert!(resolve_range(None, Some("2026-12-01"), Some("2026-11-30"), today).is_err());

        // 366 inclusive days is allowed; 367 is not.
        assert_eq!(
            resolve_range(None, Some("2026-01-01"), Some("2027-01-01"), today),
            Ok((
                NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            ))
        );
        assert!(resolve_range(None, Some("2026-01-01"), Some("2027-01-02"), today).is_err());
    }

    #[test]
    fn reads_a_gzipped_daily_file() {
        let dir = tempfile::tempdir().unwrap();
        write_gz_log(
            dir.path(),
            "coin",
            DATE,
            &[
                record(
                    "2026-11-30T10:00:00+08:00",
                    "coin",
                    "youtube",
                    "abc",
                    "award",
                ),
                record(
                    "2026-11-30T12:00:00+08:00",
                    "coin",
                    "youtube",
                    "abc",
                    "award",
                ),
            ],
        );

        let (rows, total) = read_audit(
            dir.path(),
            date(),
            date(),
            &[Category::Coin],
            None,
            None,
            100,
            0,
        )
        .unwrap();

        assert_eq!(total, 2);
        assert_eq!(time_of(&rows[0]), "2026-11-30T12:00:00+08:00");
        assert_eq!(time_of(&rows[1]), "2026-11-30T10:00:00+08:00");
    }

    #[test]
    fn corrupt_gzip_is_skipped_instead_of_failing() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(format!("coin-{DATE}.log.gz")),
            b"this is not a gzip archive",
        )
        .unwrap();

        let (rows, total) = read_audit(
            dir.path(),
            date(),
            date(),
            &[Category::Coin],
            None,
            None,
            100,
            0,
        )
        .unwrap();

        assert_eq!(total, 0);
        assert!(rows.is_empty());
    }
}
