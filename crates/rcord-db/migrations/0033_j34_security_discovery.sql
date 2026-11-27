ALTER TABLE sessions ADD COLUMN access_expires_at INTEGER;

ALTER TABLE sessions ADD COLUMN sudo_until INTEGER;

CREATE TABLE IF NOT EXISTS session_refresh_tokens (
    token_hash TEXT PRIMARY KEY NOT NULL CHECK (length(token_hash) = 64),
    session_id INTEGER NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    consumed_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_refresh_tokens_session ON session_refresh_tokens (session_id);

CREATE TABLE IF NOT EXISTS login_lockouts (
    key TEXT PRIMARY KEY NOT NULL,
    failures INTEGER NOT NULL DEFAULT 0 CHECK (failures >= 0),
    locked_until INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_login_lockouts_updated ON login_lockouts (updated_at);

CREATE TABLE IF NOT EXISTS admin_security_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at INTEGER NOT NULL,
    user_id INTEGER,
    ip_addr TEXT,
    user_agent TEXT,
    method TEXT NOT NULL,
    route TEXT NOT NULL,
    status INTEGER NOT NULL,
    outcome TEXT NOT NULL CHECK (outcome IN ('allowed', 'denied', 'host')),
    detail TEXT
);

CREATE INDEX IF NOT EXISTS idx_admin_security_log_created ON admin_security_log (created_at);

ALTER TABLE guilds ADD COLUMN is_discoverable INTEGER NOT NULL DEFAULT 0 CHECK (is_discoverable IN (0, 1));

ALTER TABLE guilds ADD COLUMN discover_category TEXT
    CHECK (discover_category IS NULL OR discover_category IN ('gaming', 'music', 'entertainment', 'science_tech', 'education'));

ALTER TABLE guilds ADD COLUMN discover_description TEXT NOT NULL DEFAULT '';

CREATE INDEX IF NOT EXISTS idx_guilds_discoverable ON guilds (is_discoverable) WHERE is_discoverable = 1;
