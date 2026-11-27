ALTER TABLE users ADD COLUMN pronouns TEXT;

ALTER TABLE users ADD COLUMN theme_primary INTEGER;

ALTER TABLE users ADD COLUMN theme_accent INTEGER;

ALTER TABLE users ADD COLUMN avatar_decoration TEXT;

ALTER TABLE relationships ADD COLUMN friend_nickname TEXT;

CREATE TABLE IF NOT EXISTS user_showcase_games (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 4),
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 64),
    PRIMARY KEY (user_id, position)
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS user_connections (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    provider TEXT NOT NULL CHECK (provider IN ('spotify', 'steam', 'github', 'twitch', 'playstation', 'xbox', 'youtube', 'riot')),
    display_name TEXT NOT NULL CHECK (length(display_name) BETWEEN 1 AND 64),
    url TEXT CHECK (url IS NULL OR (length(url) <= 512 AND substr(url, 1, 8) = 'https://')),
    visible INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, provider)
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS user_activity_history (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('playing', 'listening', 'watching', 'streaming')),
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 128),
    details TEXT,
    started_at INTEGER NOT NULL,
    ended_at INTEGER NOT NULL,
    in_guilds INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_user_activity_history_user
    ON user_activity_history (user_id, ended_at DESC, id DESC);
