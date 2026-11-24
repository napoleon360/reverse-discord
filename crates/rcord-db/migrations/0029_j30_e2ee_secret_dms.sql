CREATE TABLE IF NOT EXISTS user_e2ee_keys (
    user_id INTEGER PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    public_key_jwk TEXT NOT NULL CHECK (json_valid(public_key_jwk) AND length(public_key_jwk) <= 512),
    updated_at INTEGER NOT NULL
);

ALTER TABLE dm_channels ADD COLUMN is_encrypted INTEGER NOT NULL DEFAULT 0 CHECK (is_encrypted IN (0, 1));

ALTER TABLE dm_messages ADD COLUMN ciphertext TEXT;
ALTER TABLE dm_messages ADD COLUMN nonce TEXT;
ALTER TABLE dm_messages ADD COLUMN sender_key_id TEXT;

CREATE INDEX IF NOT EXISTS idx_dm_channels_encrypted ON dm_channels (id) WHERE is_encrypted = 1;

DROP TRIGGER IF EXISTS dm_messages_fts_after_insert;

CREATE TRIGGER dm_messages_fts_after_insert AFTER INSERT ON dm_messages
WHEN new.deleted = 0 AND new.ciphertext IS NULL
BEGIN
    INSERT INTO dm_messages_fts (rowid, content, dm_id)
    VALUES (new.id, new.content, new.dm_id);
END;

DROP TRIGGER IF EXISTS dm_messages_fts_after_update;

CREATE TRIGGER dm_messages_fts_after_update AFTER UPDATE OF content, deleted, dm_id, ciphertext ON dm_messages
BEGIN
    DELETE FROM dm_messages_fts WHERE rowid = old.id;
    INSERT INTO dm_messages_fts (rowid, content, dm_id)
    SELECT new.id, new.content, new.dm_id WHERE new.deleted = 0 AND new.ciphertext IS NULL;
END;
