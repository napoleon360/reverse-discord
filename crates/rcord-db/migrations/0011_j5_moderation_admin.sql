CREATE TABLE IF NOT EXISTS guild_bans (
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    moderator_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    reason TEXT,
    created_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER)),
    PRIMARY KEY (guild_id, user_id)
);

ALTER TABLE guild_members ADD COLUMN communication_disabled_until INTEGER;

CREATE TABLE IF NOT EXISTS audit_logs (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    actor_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    target_id INTEGER,
    action_type TEXT NOT NULL,
    changes_json TEXT,
    reason TEXT,
    created_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER))
);

CREATE INDEX IF NOT EXISTS idx_audit_logs_guild ON audit_logs (guild_id, id DESC);

CREATE TABLE IF NOT EXISTS reports (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    reporter_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    target_user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    target_message_id INTEGER,
    channel_id INTEGER REFERENCES channels (id) ON DELETE SET NULL,
    message_content TEXT,
    reason TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'resolved', 'dismissed')),
    resolved_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    resolved_at INTEGER,
    created_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER))
);

CREATE INDEX IF NOT EXISTS idx_reports_guild ON reports (guild_id, status, id DESC);

ALTER TABLE users ADD COLUMN is_instance_admin INTEGER NOT NULL DEFAULT 0;
ALTER TABLE users ADD COLUMN is_disabled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE users ADD COLUMN storage_used_bytes INTEGER NOT NULL DEFAULT 0;
ALTER TABLE users ADD COLUMN storage_quota_bytes INTEGER;
ALTER TABLE users ADD COLUMN deleted_at INTEGER;

UPDATE users
SET storage_used_bytes = COALESCE(
    (SELECT SUM(a.size_bytes) FROM attachments a WHERE a.uploader_id = users.id),
    0
);

CREATE TRIGGER IF NOT EXISTS attachments_storage_after_insert AFTER INSERT ON attachments
WHEN new.uploader_id IS NOT NULL
BEGIN
    UPDATE users SET storage_used_bytes = storage_used_bytes + new.size_bytes
    WHERE id = new.uploader_id;
END;

CREATE TRIGGER IF NOT EXISTS attachments_storage_after_delete AFTER DELETE ON attachments
WHEN old.uploader_id IS NOT NULL
BEGIN
    UPDATE users SET storage_used_bytes = MAX(storage_used_bytes - old.size_bytes, 0)
    WHERE id = old.uploader_id;
END;

CREATE TRIGGER IF NOT EXISTS attachments_storage_after_update AFTER UPDATE OF size_bytes, uploader_id ON attachments
BEGIN
    UPDATE users SET storage_used_bytes = MAX(storage_used_bytes - old.size_bytes, 0)
    WHERE id = old.uploader_id;
    UPDATE users SET storage_used_bytes = storage_used_bytes + new.size_bytes
    WHERE id = new.uploader_id;
END;

CREATE TABLE IF NOT EXISTS instance_settings (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);

INSERT OR IGNORE INTO instance_settings (key, value) VALUES
    ('registration_mode', 'open'),
    ('max_file_bytes', '10485760'),
    ('pending_upload_retention_hours', '24');

CREATE TABLE IF NOT EXISTS instance_invites (
    code TEXT PRIMARY KEY NOT NULL,
    created_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    max_uses INTEGER,
    uses INTEGER NOT NULL DEFAULT 0,
    expires_at INTEGER,
    created_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER))
);
