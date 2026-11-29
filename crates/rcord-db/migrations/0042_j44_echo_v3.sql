ALTER TABLE user_afk ADD COLUMN until INTEGER;

ALTER TABLE user_afk ADD COLUMN absence_id INTEGER NOT NULL DEFAULT 0;

ALTER TABLE user_afk ADD COLUMN missed INTEGER NOT NULL DEFAULT 0 CHECK (missed >= 0);

UPDATE user_afk SET absence_id = since;

CREATE TABLE IF NOT EXISTS user_afk_mentions (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    message_id INTEGER NOT NULL,
    absence_id INTEGER NOT NULL,
    guild_id INTEGER,
    channel_id INTEGER,
    dm_id INTEGER,
    author_id INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    closed_at INTEGER,
    PRIMARY KEY (user_id, message_id),
    CHECK (
        (guild_id IS NOT NULL AND channel_id IS NOT NULL AND dm_id IS NULL)
        OR (guild_id IS NULL AND channel_id IS NULL AND dm_id IS NOT NULL)
    )
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_user_afk_mentions_created ON user_afk_mentions (created_at);
