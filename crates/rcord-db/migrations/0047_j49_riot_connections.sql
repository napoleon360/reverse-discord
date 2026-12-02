CREATE TABLE user_connections_j49 (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    provider TEXT NOT NULL CHECK (provider IN ('github', 'spotify', 'twitch', 'steam', 'riot', 'domain')),
    external_id TEXT NOT NULL CHECK (length(external_id) BETWEEN 1 AND 255),
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 253),
    profile_url TEXT CHECK (profile_url IS NULL OR (length(profile_url) <= 512 AND substr(profile_url, 1, 8) = 'https://')),
    metadata TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(metadata)),
    access_token TEXT CHECK (access_token IS NULL OR substr(access_token, 1, 5) = 'enc1:'),
    refresh_token TEXT CHECK (refresh_token IS NULL OR substr(refresh_token, 1, 5) = 'enc1:'),
    token_expires_at INTEGER,
    show_on_profile INTEGER NOT NULL DEFAULT 1 CHECK (show_on_profile IN (0, 1)),
    show_metadata INTEGER NOT NULL DEFAULT 1 CHECK (show_metadata IN (0, 1)),
    show_activity INTEGER NOT NULL DEFAULT 0 CHECK (show_activity IN (0, 1)),
    created_at INTEGER NOT NULL,
    refreshed_at INTEGER NOT NULL,
    UNIQUE (user_id, provider, external_id)
);

INSERT INTO user_connections_j49 (
    id, user_id, provider, external_id, name, profile_url, metadata, access_token, refresh_token,
    token_expires_at, show_on_profile, show_metadata, show_activity, created_at, refreshed_at
)
SELECT
    id, user_id, provider, external_id, name, profile_url, metadata, access_token, refresh_token,
    token_expires_at, show_on_profile, show_metadata, show_activity, created_at, refreshed_at
FROM user_connections;

DROP TABLE user_connections;

ALTER TABLE user_connections_j49 RENAME TO user_connections;

CREATE INDEX IF NOT EXISTS idx_user_connections_activity
    ON user_connections (provider, user_id) WHERE show_activity = 1;

DROP TABLE IF EXISTS connection_flows;

CREATE TABLE connection_flows (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    provider TEXT NOT NULL CHECK (provider IN ('github', 'spotify', 'twitch', 'steam', 'riot')),
    ticket_hash BLOB UNIQUE CHECK (ticket_hash IS NULL OR length(ticket_hash) = 32),
    state_hash BLOB UNIQUE CHECK (state_hash IS NULL OR length(state_hash) = 32),
    binding_hash BLOB CHECK (binding_hash IS NULL OR length(binding_hash) = 32),
    ticket_expires_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_connection_flows_user ON connection_flows (user_id, provider);

CREATE INDEX IF NOT EXISTS idx_connection_flows_expiry ON connection_flows (expires_at);
