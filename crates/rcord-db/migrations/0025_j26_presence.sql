ALTER TABLE users ADD COLUMN custom_status_text TEXT CHECK (custom_status_text IS NULL OR length(custom_status_text) BETWEEN 1 AND 128);
ALTER TABLE users ADD COLUMN custom_status_emoji TEXT CHECK (custom_status_emoji IS NULL OR length(custom_status_emoji) BETWEEN 1 AND 32);
ALTER TABLE users ADD COLUMN custom_status_expires_at INTEGER CHECK (custom_status_expires_at IS NULL OR custom_status_expires_at > 0);

UPDATE users SET custom_status_text = trim(custom_status)
    WHERE custom_status IS NOT NULL AND length(trim(custom_status)) BETWEEN 1 AND 128;

CREATE INDEX IF NOT EXISTS idx_users_custom_status_expiry ON users (custom_status_expires_at)
    WHERE custom_status_expires_at IS NOT NULL;
