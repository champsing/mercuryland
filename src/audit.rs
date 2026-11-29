//! Thread-safe JSONL audit log writer.
//!
//! Each [`Category`] gets its own daily file (`{category}-{YYYY-MM-DD}.log`) under
//! the configured directory. Dates and timestamps are always written in UTC+8.
//! Audit failures are never allowed to bubble up into business operations: the
//! global [`record`] entry point logs and swallows errors.

use chrono::{DateTime, FixedOffset, NaiveDate, SecondsFormat, Utc};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::env;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, RwLock};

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

#[cfg(test)]
mod tests {
    use super::*;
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
}
