CREATE TABLE IF NOT EXISTS stage_channels (
    channel_id INTEGER PRIMARY KEY NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    stage_topic TEXT NOT NULL DEFAULT '' CHECK (length(stage_topic) <= 120),
    topic_set_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    topic_set_at INTEGER
);

CREATE TABLE IF NOT EXISTS stage_speakers (
    channel_id INTEGER NOT NULL REFERENCES stage_channels (channel_id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    promoted_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    promoted_at INTEGER NOT NULL,
    PRIMARY KEY (channel_id, user_id)
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS channel_feeds (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('rss', 'github_releases', 'github_commits')),
    source_url TEXT NOT NULL CHECK (length(source_url) BETWEEN 1 AND 2048),
    normalized_url TEXT NOT NULL CHECK (length(normalized_url) BETWEEN 1 AND 2048),
    title TEXT NOT NULL DEFAULT '' CHECK (length(title) <= 256),
    last_item_id TEXT CHECK (last_item_id IS NULL OR length(last_item_id) <= 1024),
    last_etag TEXT CHECK (last_etag IS NULL OR length(last_etag) <= 256),
    last_modified TEXT CHECK (last_modified IS NULL OR length(last_modified) <= 64),
    last_checked_at INTEGER,
    last_error TEXT CHECK (last_error IS NULL OR length(last_error) <= 200),
    error_count INTEGER NOT NULL DEFAULT 0 CHECK (error_count >= 0),
    created_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (channel_id, normalized_url)
);

CREATE INDEX IF NOT EXISTS idx_channel_feeds_guild ON channel_feeds (guild_id);

CREATE INDEX IF NOT EXISTS idx_channel_feeds_due ON channel_feeds (last_checked_at) WHERE error_count < 10;

ALTER TABLE message_app_data ADD COLUMN feed_id INTEGER;

CREATE TABLE IF NOT EXISTS instance_vapid_keys (
    id INTEGER PRIMARY KEY NOT NULL CHECK (id = 1),
    private_key BLOB NOT NULL CHECK (length(private_key) = 32),
    public_key BLOB NOT NULL CHECK (length(public_key) = 65),
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS push_subscriptions (
    id INTEGER PRIMARY KEY NOT NULL,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    session_id INTEGER NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    endpoint TEXT NOT NULL UNIQUE CHECK (length(endpoint) BETWEEN 1 AND 1024),
    p256dh BLOB NOT NULL CHECK (length(p256dh) = 65),
    auth BLOB NOT NULL CHECK (length(auth) = 16),
    created_at INTEGER NOT NULL,
    last_sent_at INTEGER,
    failures INTEGER NOT NULL DEFAULT 0 CHECK (failures >= 0)
);

CREATE INDEX IF NOT EXISTS idx_push_subscriptions_user ON push_subscriptions (user_id);

CREATE INDEX IF NOT EXISTS idx_push_subscriptions_session ON push_subscriptions (session_id);

ALTER TABLE user_ui_preferences ADD COLUMN data_saver_mode INTEGER NOT NULL DEFAULT 0 CHECK (data_saver_mode IN (0, 1));
