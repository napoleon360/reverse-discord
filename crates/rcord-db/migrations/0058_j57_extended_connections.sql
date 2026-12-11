CREATE TABLE user_connections_j57 (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    provider TEXT NOT NULL CHECK (length(provider) BETWEEN 1 AND 32 AND provider NOT GLOB '*[^a-z0-9_]*'),
    external_id TEXT NOT NULL CHECK (length(external_id) BETWEEN 1 AND 255),
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 253),
    profile_url TEXT CHECK (profile_url IS NULL OR (length(profile_url) <= 512 AND substr(profile_url, 1, 8) = 'https://')),
    metadata TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(metadata)),
    access_token TEXT CHECK (access_token IS NULL OR access_token GLOB 'enc[0-9]:*'),
    refresh_token TEXT CHECK (refresh_token IS NULL OR refresh_token GLOB 'enc[0-9]:*'),
    token_expires_at INTEGER,
    show_on_profile INTEGER NOT NULL DEFAULT 1 CHECK (show_on_profile IN (0, 1)),
    show_metadata INTEGER NOT NULL DEFAULT 1 CHECK (show_metadata IN (0, 1)),
    show_activity INTEGER NOT NULL DEFAULT 0 CHECK (show_activity IN (0, 1)),
    created_at INTEGER NOT NULL,
    refreshed_at INTEGER NOT NULL,
    dpop_key TEXT CHECK (dpop_key IS NULL OR dpop_key GLOB 'enc[0-9]:*'),
    session TEXT CHECK (session IS NULL OR (length(session) <= 4096 AND json_valid(session))),
    UNIQUE (user_id, provider, external_id)
);

INSERT INTO user_connections_j57 (
    id, user_id, provider, external_id, name, profile_url, metadata, access_token, refresh_token,
    token_expires_at, show_on_profile, show_metadata, show_activity, created_at, refreshed_at
)
SELECT
    id, user_id, provider, external_id, name, profile_url, metadata, access_token, refresh_token,
    token_expires_at, show_on_profile, show_metadata, show_activity, created_at, refreshed_at
FROM user_connections;

DROP TABLE user_connections;

ALTER TABLE user_connections_j57 RENAME TO user_connections;

CREATE INDEX IF NOT EXISTS idx_user_connections_activity
    ON user_connections (provider, user_id) WHERE show_activity = 1;

DROP TABLE IF EXISTS connection_flows;

CREATE TABLE connection_flows (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    provider TEXT NOT NULL CHECK (length(provider) BETWEEN 1 AND 32 AND provider NOT GLOB '*[^a-z0-9_]*'),
    state_hash BLOB UNIQUE CHECK (state_hash IS NULL OR length(state_hash) = 32),
    binding_hash BLOB CHECK (binding_hash IS NULL OR length(binding_hash) = 32),
    desktop INTEGER NOT NULL DEFAULT 0 CHECK (desktop IN (0, 1)),
    claim_hash BLOB UNIQUE CHECK (claim_hash IS NULL OR length(claim_hash) = 32),
    pending TEXT CHECK (pending IS NULL OR pending GLOB 'enc[0-9]:*'),
    dpop_key TEXT CHECK (dpop_key IS NULL OR dpop_key GLOB 'enc[0-9]:*'),
    session TEXT CHECK (session IS NULL OR (length(session) <= 4096 AND json_valid(session))),
    expires_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_connection_flows_user ON connection_flows (user_id, provider);

CREATE INDEX IF NOT EXISTS idx_connection_flows_expiry ON connection_flows (expires_at);
