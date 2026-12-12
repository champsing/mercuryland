-- The guardian architecture replaces the session dump with per-message
-- ciphertexts. Rebuild only the columns, preserving the anonymous number
-- sequence.
DROP INDEX IF EXISTS idx_anonymous_message_session;

ALTER TABLE anonymous_message DROP COLUMN session_id;
ALTER TABLE anonymous_message DROP COLUMN record_channel_id;
ALTER TABLE anonymous_message DROP COLUMN record_message_id;
ALTER TABLE anonymous_message DROP COLUMN revealed_at;
ALTER TABLE anonymous_message DROP COLUMN revealed_by;

ALTER TABLE anonymous_message ADD COLUMN guardian_ciphertext BLOB;
ALTER TABLE anonymous_message ADD COLUMN guardian_status TEXT NOT NULL DEFAULT 'pending';
ALTER TABLE anonymous_message ADD COLUMN guardian_envelope_id INTEGER;
ALTER TABLE anonymous_message ADD COLUMN guardian_sent_at TEXT;
ALTER TABLE anonymous_message ADD COLUMN guardian_attempt_at TEXT;

CREATE INDEX idx_anonymous_message_guardian ON anonymous_message(guardian_status);

DROP TABLE IF EXISTS anonymous_session;
