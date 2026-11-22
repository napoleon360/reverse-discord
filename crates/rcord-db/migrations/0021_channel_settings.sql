ALTER TABLE channels ADD COLUMN topic TEXT NOT NULL DEFAULT '' CHECK (length(topic) <= 1024);

ALTER TABLE channels ADD COLUMN slowmode_secs INTEGER NOT NULL DEFAULT 0 CHECK (slowmode_secs BETWEEN 0 AND 21600);

ALTER TABLE channels ADD COLUMN user_limit INTEGER NOT NULL DEFAULT 0 CHECK (user_limit BETWEEN 0 AND 99);

CREATE TABLE IF NOT EXISTS channel_slowmode (
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    last_sent_at INTEGER NOT NULL,
    PRIMARY KEY (channel_id, user_id)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_channel_slowmode_sent ON channel_slowmode (last_sent_at);
