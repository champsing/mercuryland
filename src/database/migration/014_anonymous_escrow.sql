CREATE TABLE anonymous_session (
    id TEXT PRIMARY KEY NOT NULL,
    started_at TEXT NOT NULL,
    ended_at TEXT,
    status TEXT NOT NULL,
    record_channel_id INTEGER,
    dump_message_id INTEGER,
    author_count INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE anonymous_message (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    author_hash TEXT NOT NULL,
    content TEXT NOT NULL,
    image_url TEXT,
    guild_id INTEGER NOT NULL,
    public_channel_id INTEGER NOT NULL,
    public_message_id INTEGER,
    record_channel_id INTEGER,
    record_message_id INTEGER,
    created_at TEXT NOT NULL,
    revealed_at TEXT,
    revealed_by INTEGER
);

CREATE UNIQUE INDEX idx_anonymous_message_public
    ON anonymous_message(public_message_id);
CREATE INDEX idx_anonymous_message_session
    ON anonymous_message(session_id);

-- Keep the visible anonymous numbering continuous with the legacy table.
INSERT INTO sqlite_sequence(name, seq)
SELECT 'anonymous_message', COALESCE(MAX(id), 0) FROM anonymous;

DROP TABLE anonymous;
