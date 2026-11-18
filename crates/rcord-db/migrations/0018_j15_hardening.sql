ALTER TABLE user_backup_codes ADD COLUMN salt TEXT;

CREATE TABLE IF NOT EXISTS login_devices (
    token_hash TEXT PRIMARY KEY NOT NULL,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL,
    CHECK (length(token_hash) = 64)
);

CREATE INDEX IF NOT EXISTS idx_login_devices_user ON login_devices (user_id, last_used_at);

CREATE TABLE IF NOT EXISTS auth_throttle (
    key TEXT PRIMARY KEY NOT NULL,
    window_start INTEGER NOT NULL,
    hits INTEGER NOT NULL,
    CHECK (length(key) <= 160),
    CHECK (hits >= 0)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_auth_throttle_window ON auth_throttle (window_start);

UPDATE users SET avatar_path = NULL
WHERE avatar_path LIKE 'http://%' OR avatar_path LIKE 'https://%' OR avatar_path LIKE '//%';

UPDATE users SET banner_path = NULL
WHERE banner_path LIKE 'http://%' OR banner_path LIKE 'https://%' OR banner_path LIKE '//%';

UPDATE guilds SET icon_path = NULL
WHERE icon_path LIKE 'http://%' OR icon_path LIKE 'https://%' OR icon_path LIKE '//%';

UPDATE guilds SET banner_path = NULL
WHERE banner_path LIKE 'http://%' OR banner_path LIKE 'https://%' OR banner_path LIKE '//%';

UPDATE guild_members SET guild_avatar_path = NULL
WHERE guild_avatar_path LIKE 'http://%' OR guild_avatar_path LIKE 'https://%' OR guild_avatar_path LIKE '//%';
