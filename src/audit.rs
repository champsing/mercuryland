//! Thread-safe JSONL audit log writer.
//!
//! Each [`Category`] gets its own daily file (`{category}-{YYYY-MM-DD}.log`) under
//! the configured directory. Dates and timestamps are always written in UTC+8.
//! Audit failures are never allowed to bubble up into business operations: the
//! global [`record`] entry point logs and swallows errors.

use chrono::{DateTime, FixedOffset, Months, NaiveDate, SecondsFormat, Utc};
use flate2::Compression;
use flate2::write::GzEncoder;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::env;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::Duration;

/// Audit category; one daily file per category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Auth,
    Penalty,
    Video,
    Image,
    Setting,
    Wheel,
    Coin,
    User,
    Vote,
}

impl Category {
    /// Every category, in declaration order.
    pub const ALL: [Category; 9] = [
        Category::Auth,
        Category::Penalty,
        Category::Video,
        Category::Image,
        Category::Setting,
        Category::Wheel,
        Category::Coin,
        Category::User,
        Category::Vote,
    ];

    /// The snake_case stem used in daily file names.
    pub fn file_stem(self) -> &'static str {
        match self {
            Category::Auth => "auth",
            Category::Penalty => "penalty",
            Category::Video => "video",
            Category::Image => "image",
            Category::Setting => "setting",
            Category::Wheel => "wheel",
            Category::Coin => "coin",
            Category::User => "user",
            Category::Vote => "vote",
        }
    }

    /// Parse a category from its daily-file stem, e.g. `"penalty"`.
    pub fn from_stem(stem: &str) -> Option<Category> {
        match stem {
            "auth" => Some(Category::Auth),
            "penalty" => Some(Category::Penalty),
            "video" => Some(Category::Video),
            "image" => Some(Category::Image),
            "setting" => Some(Category::Setting),
            "wheel" => Some(Category::Wheel),
            "coin" => Some(Category::Coin),
            "user" => Some(Category::User),
            "vote" => Some(Category::Vote),
            _ => None,
        }
    }

    /// How long this category's daily files are retained.
    pub fn retention(self) -> Retention {
        match self {
            Category::Auth => Retention::Months(3),
            Category::Coin | Category::Wheel => Retention::Months(6),
            Category::Penalty
            | Category::Video
            | Category::Image
            | Category::Setting
            | Category::User
            | Category::Vote => Retention::Forever,
        }
    }
}

/// Retention policy for a category's daily files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retention {
    /// Keep every file.
    Forever,
    /// Keep files whose date is within this many calendar months of today.
    Months(u32),
}

/// Who performed the audited action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    Admin,
    Discord,
    Youtube,
    System,
    Anonymous,
}

/// The acting principal of an audit record.
#[derive(Debug, Clone, Serialize)]
pub struct Actor {
    pub kind: ActorKind,
    pub id: String,
}

impl Actor {
    pub fn admin(id: u64) -> Self {
        Self {
            kind: ActorKind::Admin,
            id: id.to_string(),
        }
    }

    pub fn discord(id: u64) -> Self {
        Self {
            kind: ActorKind::Discord,
            id: id.to_string(),
        }
    }

    pub fn youtube(id: impl Into<String>) -> Self {
        Self {
            kind: ActorKind::Youtube,
            id: id.into(),
        }
    }

    pub fn system(id: &str) -> Self {
        Self {
            kind: ActorKind::System,
            id: id.to_string(),
        }
    }

    pub fn anonymous() -> Self {
        Self {
            kind: ActorKind::Anonymous,
            id: String::new(),
        }
    }
}

/// The entity an audit record acted upon.
#[derive(Debug, Clone, Serialize)]
pub struct Target {
    pub table: Option<&'static str>,
    pub id: Option<String>,
}

/// A single audit event, serialized as one line in a category's daily file.
#[derive(Debug, Clone, Serialize)]
pub struct AuditRecord {
    category: Category,
    actor: Actor,
    action: &'static str,
    target: Option<Target>,
    before: Option<Value>,
    after: Option<Value>,
    amount: Option<i64>,
    balance: Option<i64>,
    source: Option<&'static str>,
    extra: Option<Value>,
}

impl AuditRecord {
    pub fn new(category: Category, actor: Actor, action: &'static str) -> Self {
        Self {
            category,
            actor,
            action,
            target: None,
            before: None,
            after: None,
            amount: None,
            balance: None,
            source: None,
            extra: None,
        }
    }

    /// Attach a target row, e.g. `("penalty", 42)`.
    pub fn target(mut self, table: &'static str, id: impl ToString) -> Self {
        self.target = Some(Target {
            table: Some(table),
            id: Some(id.to_string()),
        });
        self
    }

    /// Attach a target whose table may be unknown.
    pub fn target_opt(mut self, table: Option<&'static str>, id: impl ToString) -> Self {
        self.target = Some(Target {
            table,
            id: Some(id.to_string()),
        });
        self
    }

    /// Capture the state before the change. Serialization is infallible.
    pub fn before<T: Serialize>(mut self, value: &T) -> Self {
        self.before = Some(sanitize_json(value));
        self
    }

    /// Capture an optional "before" value. Serialization is infallible.
    pub fn before_opt<T: Serialize>(mut self, value: Option<&T>) -> Self {
        self.before = value.map(sanitize_json);
        self
    }

    /// Capture the state after the change. Serialization is infallible.
    pub fn after<T: Serialize>(mut self, value: &T) -> Self {
        self.after = Some(sanitize_json(value));
        self
    }

    /// Capture a raw JSON "after" value; sanitized before serialization.
    pub fn after_json(mut self, mut value: Value) -> Self {
        sanitize_value(&mut value);
        self.after = Some(value);
        self
    }

    pub fn amount(mut self, amount: i64) -> Self {
        self.amount = Some(amount);
        self
    }

    pub fn balance(mut self, balance: i64) -> Self {
        self.balance = Some(balance);
        self
    }

    pub fn source(mut self, source: &'static str) -> Self {
        self.source = Some(source);
        self
    }

    /// Attach arbitrary extra JSON; sanitized before serialization.
    pub fn extra(mut self, mut value: Value) -> Self {
        sanitize_value(&mut value);
        self.extra = Some(value);
        self
    }
}

/// Object keys whose lowercase form is redacted entirely (at any depth).
const REDACTED_KEYS: [&str; 4] = ["data", "token", "secret", "authorization"];
/// Strings longer than this many UTF-8 bytes are replaced by a truncation object.
const MAX_STRING_BYTES: usize = 32 * 1024;
/// Number of leading chars retained in a truncated string's preview.
const PREVIEW_CHARS: usize = 1024;

fn sanitize_json<T: Serialize>(value: &T) -> Value {
    let mut value = serde_json::to_value(value).unwrap_or(Value::Null);
    sanitize_value(&mut value);
    value
}

/// Recursively redact sensitive object keys and truncate oversized strings.
fn sanitize_value(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|key, _| !REDACTED_KEYS.contains(&key.to_lowercase().as_str()));
            for child in map.values_mut() {
                sanitize_value(child);
            }
        }
        Value::Array(items) => {
            for child in items.iter_mut() {
                sanitize_value(child);
            }
        }
        Value::String(text) if text.len() > MAX_STRING_BYTES => {
            let len = text.len();
            let preview: String = text.chars().take(PREVIEW_CHARS).collect();
            let sha256 = hash_secret(text);
            *value = serde_json::json!({
                "truncated": true,
                "len": len,
                "sha256": sha256,
                "preview": preview,
            });
        }
        _ => {}
    }
}

/// Lowercase SHA-256 hex digest of `secret`, used to fingerprint redacted values.
pub fn hash_secret(secret: &str) -> String {
    let digest = Sha256::digest(secret.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// UTC+8, the timezone used for every audit file and timestamp.
fn utc8() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).expect("UTC+8 is a valid fixed offset")
}

struct State {
    dir: PathBuf,
    open: HashMap<Category, (NaiveDate, File)>,
}

/// Thread-safe JSONL audit writer with per-category daily rotation.
pub struct AuditWriter {
    state: Mutex<State>,
}

impl AuditWriter {
    /// Create a writer rooted at `dir`, creating the directory if needed.
    pub fn new(dir: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&dir)?;
        Ok(Self {
            state: Mutex::new(State {
                dir,
                open: HashMap::new(),
            }),
        })
    }

    /// Append `record` to its category's daily file, choosing the date from `now`.
    ///
    /// Serialization happens before the mutex is taken; the lock only covers file
    /// selection and the append.
    pub fn write_at(&self, record: &AuditRecord, now: DateTime<FixedOffset>) -> io::Result<()> {
        let now = now.with_timezone(&utc8());
        let date = now.date_naive();
        let time = now.to_rfc3339_opts(SecondsFormat::Millis, false);
        let category = record.category;

        let line = Line {
            schema: 1,
            time,
            record,
        };
        let mut buffer = serde_json::to_vec(&line).map_err(io::Error::other)?;
        buffer.push(b'\n');

        let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
        let path = state.dir.join(format!(
            "{}-{}.log",
            category.file_stem(),
            date.format("%Y-%m-%d")
        ));

        let current = matches!(state.open.get(&category), Some((d, _)) if *d == date);
        if current {
            let (_, file) = state
                .open
                .get_mut(&category)
                .expect("entry checked above must exist");
            file.write_all(&buffer)?;
            file.flush()?;
        } else {
            // Recreate the directory in case it was removed since the last write.
            fs::create_dir_all(&state.dir)?;
            let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
            file.write_all(&buffer)?;
            file.flush()?;
            state.open.insert(category, (date, file));
        }

        Ok(())
    }

    /// Drop every open category handle whose stored date is not `today`.
    ///
    /// A handle to a past day pins that file's inode: pruning it would not free
    /// the disk space until the category is written to again, and an external
    /// rename would leave the writer appending to an unlinked inode. Releasing
    /// stale handles is safe because the writer reopens the file whenever the
    /// date changes anyway.
    pub fn release_stale(&self, today: NaiveDate) -> usize {
        let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
        let before = state.open.len();
        state.open.retain(|_, (date, _)| *date == today);
        before - state.open.len()
    }
}

#[derive(Serialize)]
struct Line<'a> {
    schema: u32,
    time: String,
    #[serde(flatten)]
    record: &'a AuditRecord,
}

static WRITER: LazyLock<RwLock<Option<Arc<AuditWriter>>>> = LazyLock::new(|| RwLock::new(None));

/// Initialize the global writer from `AUDIT_LOG_DIR` (default `logs`).
///
/// A failure disables auditing and is logged; it never panics.
pub fn init() {
    let dir = env::var("AUDIT_LOG_DIR").unwrap_or_else(|_| String::from("logs"));
    match init_with_dir(PathBuf::from(&dir)) {
        Ok(()) => log::info!("audit log enabled at {dir}"),
        Err(err) => log::error!("audit log disabled, cannot initialize {dir}: {err}"),
    }
}

/// Initialize the global writer with an explicit directory.
pub fn init_with_dir(dir: PathBuf) -> io::Result<()> {
    let writer = AuditWriter::new(dir)?;
    let mut slot = WRITER.write().unwrap_or_else(|err| err.into_inner());
    *slot = Some(Arc::new(writer));
    Ok(())
}

/// Append a record using the global writer.
///
/// No-op when auditing is not initialized. Write failures are logged and
/// swallowed so that audit problems never fail a business operation.
pub fn record(record: AuditRecord) {
    let writer = {
        let slot = WRITER.read().unwrap_or_else(|err| err.into_inner());
        slot.clone()
    };
    let Some(writer) = writer else {
        return;
    };

    let now = Utc::now().with_timezone(&utc8());
    if let Err(err) = writer.write_at(&record, now) {
        log::error!("audit write failed for {:?}: {err}", record.category);
    }
}

/// Delete expired daily files in `dir`, returning how many were removed.
///
/// Both `{stem}-YYYY-MM-DD.log` and `{stem}-YYYY-MM-DD.log.gz` are considered.
/// Files whose stem is not a known [`Category`] and files whose date cannot be
/// parsed are left untouched. A missing directory is not an error; individual
/// delete failures are logged and skipped.
pub fn prune(dir: &Path, today: NaiveDate) -> io::Result<usize> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(err) => return Err(err),
    };

    let mut removed = 0;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                log::warn!("skipping audit log entry in {}: {err}", dir.display());
                continue;
            }
        };

        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        let Some((category, date)) = parse_daily_file_name(name) else {
            continue;
        };
        let Retention::Months(months) = category.retention() else {
            continue;
        };
        let Some(cutoff) = today.checked_sub_months(Months::new(months)) else {
            continue;
        };
        if date >= cutoff {
            continue;
        }

        let path = entry.path();
        match fs::remove_file(&path) {
            Ok(()) => removed += 1,
            Err(err) => log::warn!("failed to prune audit log {}: {err}", path.display()),
        }
    }

    Ok(removed)
}

/// Compress every closed daily audit file in `dir` into its `.log.gz` sibling,
/// returning how many files were compressed.
///
/// Only plain `{category}-YYYY-MM-DD.log` files whose date is strictly before
/// `today` are considered. **This must only ever run for dates strictly before
/// today**: today's file is still being appended to and must never be touched.
/// A missing directory is not an error. Each file is written to a temporary
/// `{name}.gz.tmp` in the same directory and renamed into place before the
/// original `.log` is removed. Existing archives are skipped, and per-file
/// failures are logged and skipped so the remaining files still make progress.
pub fn compress(dir: &Path, today: NaiveDate) -> io::Result<usize> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(err) => return Err(err),
    };

    let mut compressed = 0;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                log::warn!("skipping audit log entry in {}: {err}", dir.display());
                continue;
            }
        };

        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        // `.log.gz` files are already compressed; only plain `.log` ones qualify.
        if !name.ends_with(".log") {
            continue;
        }
        let Some((_, date)) = parse_daily_file_name(name) else {
            continue;
        };
        if date >= today {
            continue;
        }

        let source = entry.path();
        let target = dir.join(format!("{name}.gz"));
        if target.exists() {
            log::warn!(
                "skipping audit log {}: {} already exists",
                source.display(),
                target.display()
            );
            continue;
        }

        let temp = dir.join(format!("{name}.gz.tmp"));
        match compress_file(&source, &temp, &target) {
            Ok(()) => compressed += 1,
            Err(err) => {
                log::warn!("failed to compress audit log {}: {err}", source.display());
                if let Err(remove_err) = fs::remove_file(&temp)
                    && remove_err.kind() != io::ErrorKind::NotFound
                {
                    log::warn!(
                        "failed to remove temporary audit archive {}: {remove_err}",
                        temp.display()
                    );
                }
            }
        }
    }

    Ok(compressed)
}

/// Gzip `source` into `temp`, rename it to `target`, then remove `source`.
fn compress_file(source: &Path, temp: &Path, target: &Path) -> io::Result<()> {
    let mut input = File::open(source)?;
    let mut encoder = GzEncoder::new(File::create(temp)?, Compression::default());
    io::copy(&mut input, &mut encoder)?;
    let mut output = encoder.finish()?;
    output.flush()?;
    drop(output);
    drop(input);

    fs::rename(temp, target)?;
    if let Err(err) = fs::remove_file(source) {
        log::warn!(
            "compressed audit log {} but could not remove the original: {err}",
            source.display()
        );
    }
    Ok(())
}

/// Parse a daily audit file name into its category and date.
///
/// Accepts `{stem}-YYYY-MM-DD.log` and `{stem}-YYYY-MM-DD.log.gz`.
fn parse_daily_file_name(name: &str) -> Option<(Category, NaiveDate)> {
    let base = name
        .strip_suffix(".log.gz")
        .or_else(|| name.strip_suffix(".log"))?;
    for category in Category::ALL {
        let Some(rest) = base.strip_prefix(category.file_stem()) else {
            continue;
        };
        let Some(date_part) = rest.strip_prefix('-') else {
            continue;
        };
        let Ok(date) = NaiveDate::parse_from_str(date_part, "%Y-%m-%d") else {
            continue;
        };
        return Some((category, date));
    }
    None
}

/// Release stale handles on the global writer, returning how many were dropped.
///
/// Returns 0 when auditing is not initialized.
pub fn release_stale_default(today: NaiveDate) -> usize {
    let writer = {
        let slot = WRITER.read().unwrap_or_else(|err| err.into_inner());
        slot.clone()
    };
    writer.map_or(0, |writer| writer.release_stale(today))
}

/// Prune the directory named by `AUDIT_LOG_DIR` (default `logs`).
pub fn prune_default() -> io::Result<usize> {
    let dir = env::var("AUDIT_LOG_DIR").unwrap_or_else(|_| String::from("logs"));
    let today = Utc::now().with_timezone(&utc8()).date_naive();
    prune(Path::new(&dir), today)
}

/// Run one round of audit log maintenance on the blocking pool.
///
/// Stale handles are released first so that files deleted or renamed below are
/// not pinned by an open descriptor, then closed days are compressed, then
/// expired files are pruned. Each step is independent: a failure is logged and
/// the following steps still run.
fn maintenance_once() -> (usize, usize, usize) {
    let dir = env::var("AUDIT_LOG_DIR").unwrap_or_else(|_| String::from("logs"));
    let today = Utc::now().with_timezone(&utc8()).date_naive();
    let dir = Path::new(&dir);

    let released = release_stale_default(today);
    let compressed = match compress(dir, today) {
        Ok(compressed) => compressed,
        Err(err) => {
            log::error!("audit log compression failed: {err}");
            0
        }
    };
    let pruned = match prune(dir, today) {
        Ok(pruned) => pruned,
        Err(err) => {
            log::error!("audit log prune failed: {err}");
            0
        }
    };
    (released, compressed, pruned)
}

/// Compress closed audit files and prune expired ones now, then once every 24 hours.
///
/// Runs on the blocking pool; failures are logged and never panic.
pub async fn maintenance_loop() {
    loop {
        match tokio::task::spawn_blocking(maintenance_once).await {
            Ok((0, 0, 0)) => {}
            Ok((released, compressed, pruned)) => log::info!(
                "audit log maintenance: released {released} stale handle(s), \
                 compressed {compressed} file(s), pruned {pruned} expired file(s)"
            ),
            Err(err) => log::error!("audit log maintenance task failed: {err}"),
        }
        tokio::time::sleep(Duration::from_secs(24 * 60 * 60)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::GzDecoder;
    use std::io::Read;
    use std::thread;

    fn at(rfc3339: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(rfc3339).expect("valid test timestamp")
    }

    fn read_lines(path: &PathBuf) -> Vec<String> {
        fs::read_to_string(path)
            .expect("audit file should exist and be readable")
            .lines()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn writes_json_line_to_category_daily_file() {
        let dir = tempfile::tempdir().unwrap();
        let writer = AuditWriter::new(dir.path().to_path_buf()).unwrap();
        let now = at("2026-11-30T21:03:21+08:00");

        let record = AuditRecord::new(Category::Penalty, Actor::admin(7), "create")
            .target("penalty", 42)
            .before(&serde_json::json!({ "name": "old" }))
            .after(&serde_json::json!({ "name": "new" }));

        writer.write_at(&record, now).unwrap();

        let path = dir.path().join("penalty-2026-11-30.log");
        assert!(path.exists(), "expected penalty-2026-11-30.log");

        let lines = read_lines(&path);
        assert_eq!(lines.len(), 1);

        let value: Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(value["schema"], 1);
        assert!(value["time"].as_str().unwrap().contains("+08:00"));
        assert_eq!(value["category"], "penalty");
        assert_eq!(value["actor"]["kind"], "admin");
        assert_eq!(value["actor"]["id"], "7");
        assert_eq!(value["action"], "create");
        assert_eq!(value["target"]["table"], "penalty");
        assert_eq!(value["target"]["id"], "42");
        assert_eq!(value["before"]["name"], "old");
        assert_eq!(value["after"]["name"], "new");
    }

    #[test]
    fn rolls_over_at_utc8_midnight() {
        let dir = tempfile::tempdir().unwrap();
        let writer = AuditWriter::new(dir.path().to_path_buf()).unwrap();

        let before_midnight = AuditRecord::new(Category::Coin, Actor::system("clock"), "tick");
        writer
            .write_at(&before_midnight, at("2026-11-30T23:59:59+08:00"))
            .unwrap();

        let after_midnight = AuditRecord::new(Category::Coin, Actor::system("clock"), "tick");
        writer
            .write_at(&after_midnight, at("2026-12-01T00:00:00+08:00"))
            .unwrap();

        let first = dir.path().join("coin-2026-11-30.log");
        let second = dir.path().join("coin-2026-12-01.log");
        assert!(first.exists(), "expected coin-2026-11-30.log");
        assert!(second.exists(), "expected coin-2026-12-01.log");
        assert_eq!(read_lines(&first).len(), 1);
        assert_eq!(read_lines(&second).len(), 1);
    }

    #[test]
    fn redacts_blob_and_truncates_large_detail() {
        let dir = tempfile::tempdir().unwrap();
        let writer = AuditWriter::new(dir.path().to_path_buf()).unwrap();
        let now = at("2026-11-30T12:00:00+08:00");

        let detail = "x".repeat(40_000);
        let before = serde_json::json!({
            "data": [1, 2, 3],
            "detail": detail,
            "token": "abc",
        });
        let record = AuditRecord::new(Category::Image, Actor::admin(1), "update").before(&before);

        writer.write_at(&record, now).unwrap();

        let lines = read_lines(&dir.path().join("image-2026-11-30.log"));
        let value: Value = serde_json::from_str(&lines[0]).unwrap();
        let before = &value["before"];

        assert!(before.get("data").is_none(), "data must be redacted");
        assert!(before.get("token").is_none(), "token must be redacted");

        let detail = &before["detail"];
        assert_eq!(detail["truncated"], true);
        assert_eq!(detail["len"], 40_000);
        let sha256 = detail["sha256"].as_str().unwrap();
        assert_eq!(sha256.len(), 64);
        assert!(sha256.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(detail["preview"].as_str().unwrap().chars().count(), 1024);
    }

    #[test]
    fn writer_rejects_a_file_path_without_panicking() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("not_a_directory");
        fs::write(&file, b"content").unwrap();

        let result = AuditWriter::new(file);
        assert!(
            result.is_err(),
            "a regular file cannot be used as a log dir"
        );
    }

    #[test]
    fn concurrent_appends_are_whole_lines() {
        let dir = tempfile::tempdir().unwrap();
        let writer = Arc::new(AuditWriter::new(dir.path().to_path_buf()).unwrap());
        let now = at("2026-11-30T10:00:00+08:00");

        let mut handles = Vec::new();
        for thread_id in 0..8 {
            let writer = Arc::clone(&writer);
            handles.push(thread::spawn(move || {
                for i in 0..100 {
                    let record = AuditRecord::new(
                        Category::Coin,
                        Actor::youtube(format!("user-{thread_id}")),
                        "award",
                    )
                    .amount(i);
                    writer.write_at(&record, now).unwrap();
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }

        let lines = read_lines(&dir.path().join("coin-2026-11-30.log"));
        assert_eq!(lines.len(), 800);
        for line in &lines {
            serde_json::from_str::<Value>(line).expect("every line must be valid JSON");
        }
    }

    #[test]
    fn retention_mapping() {
        assert_eq!(Category::Auth.retention(), Retention::Months(3));
        assert_eq!(Category::Coin.retention(), Retention::Months(6));
        assert_eq!(Category::Wheel.retention(), Retention::Months(6));
        for category in [
            Category::Penalty,
            Category::Video,
            Category::Image,
            Category::Setting,
            Category::User,
            Category::Vote,
        ] {
            assert_eq!(category.retention(), Retention::Forever);
        }
    }

    #[test]
    fn prune_removes_expired_and_keeps_fresh_or_permanent() {
        let dir = tempfile::tempdir().unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();

        let write = |name: &str| fs::write(dir.path().join(name), b"").unwrap();

        // Expired: just before the 3/6-month cutoff.
        write("auth-2026-09-03.log");
        write("coin-2026-06-03.log.gz");
        write("wheel-2026-06-03.log");
        // Boundary-fresh: exactly at the cutoff is kept.
        write("auth-2026-09-04.log");
        write("coin-2026-06-04.log.gz");
        // Permanent categories are never pruned.
        write("penalty-2020-01-01.log");
        write("vote-2020-01-01.log.gz");
        // Unknown stem, unknown extension, and malformed date are ignored.
        write("unknown-2020-01-01.log");
        write("auth-2026-09-03.txt");
        write("auth-2020-13-99.log");

        let removed = prune(dir.path(), today).unwrap();

        assert_eq!(removed, 3);
        assert!(!dir.path().join("auth-2026-09-03.log").exists());
        assert!(!dir.path().join("coin-2026-06-03.log.gz").exists());
        assert!(!dir.path().join("wheel-2026-06-03.log").exists());
        assert!(dir.path().join("auth-2026-09-04.log").exists());
        assert!(dir.path().join("coin-2026-06-04.log.gz").exists());
        assert!(dir.path().join("penalty-2020-01-01.log").exists());
        assert!(dir.path().join("vote-2020-01-01.log.gz").exists());
        assert!(dir.path().join("unknown-2020-01-01.log").exists());
        assert!(dir.path().join("auth-2026-09-03.txt").exists());
        assert!(dir.path().join("auth-2020-13-99.log").exists());
    }

    #[test]
    fn prune_missing_directory_is_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("does-not-exist");
        let today = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();

        assert_eq!(prune(&missing, today).unwrap(), 0);
    }

    #[test]
    fn compress_archives_closed_day_and_removes_original() {
        let dir = tempfile::tempdir().unwrap();
        let first = r#"{"schema":1,"action":"penalty.insert"}"#;
        let second = r#"{"schema":1,"action":"penalty.update"}"#;
        let source = dir.path().join("penalty-2026-11-29.log");
        fs::write(&source, format!("{first}\n{second}\n")).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();

        assert_eq!(compress(dir.path(), today).unwrap(), 1);

        assert!(!source.exists(), "the original .log must be removed");
        let archived = dir.path().join("penalty-2026-11-29.log.gz");
        assert!(archived.exists(), "expected penalty-2026-11-29.log.gz");

        let mut decoder = GzDecoder::new(File::open(&archived).unwrap());
        let mut text = String::new();
        decoder.read_to_string(&mut text).unwrap();
        assert_eq!(text.lines().collect::<Vec<_>>(), vec![first, second]);
    }

    #[test]
    fn compress_leaves_today_and_unknown_files_alone() {
        let dir = tempfile::tempdir().unwrap();
        let today_file = dir.path().join("penalty-2026-11-30.log");
        let unknown = dir.path().join("notes.txt");
        fs::write(&today_file, b"{\"schema\":1}\n").unwrap();
        fs::write(&unknown, b"not an audit file\n").unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();

        assert_eq!(compress(dir.path(), today).unwrap(), 0);

        assert!(today_file.exists(), "today's file must be left untouched");
        assert!(unknown.exists(), "unknown files must be left untouched");
        assert!(!dir.path().join("penalty-2026-11-30.log.gz").exists());
        assert!(!dir.path().join("notes.txt.gz").exists());
    }

    #[test]
    fn compress_skips_existing_archive() {
        let dir = tempfile::tempdir().unwrap();
        let archived = dir.path().join("coin-2026-11-29.log.gz");
        let source = dir.path().join("coin-2026-11-29.log");
        let existing = b"pre-existing archive";
        fs::write(&archived, existing).unwrap();
        fs::write(&source, b"{\"schema\":1}\n").unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();

        assert_eq!(compress(dir.path(), today).unwrap(), 0);

        assert!(archived.exists());
        assert_eq!(fs::read(&archived).unwrap(), existing);
        assert!(source.exists(), "the original must not be deleted");
    }

    #[test]
    fn compress_missing_directory_is_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("does-not-exist");
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();

        assert_eq!(compress(&missing, today).unwrap(), 0);
    }

    #[test]
    fn release_stale_keeps_today_and_reopens_after_date_change() {
        let dir = tempfile::tempdir().unwrap();
        let writer = AuditWriter::new(dir.path().to_path_buf()).unwrap();

        let record = AuditRecord::new(Category::Penalty, Actor::system("clock"), "tick");
        writer
            .write_at(&record, at("2026-11-30T12:00:00+08:00"))
            .unwrap();

        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert_eq!(writer.release_stale(today), 1);
        assert_eq!(writer.release_stale(today), 0, "no handles left to drop");

        writer
            .write_at(&record, at("2026-12-01T00:00:01+08:00"))
            .unwrap();

        let old = dir.path().join("penalty-2026-11-30.log");
        let new = dir.path().join("penalty-2026-12-01.log");
        assert_eq!(read_lines(&old).len(), 1, "the old file must be unchanged");
        assert_eq!(read_lines(&new).len(), 1, "the new file must hold one line");
    }
}
