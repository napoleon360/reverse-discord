CREATE TABLE IF NOT EXISTS guild_sounds (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 32),
    emoji TEXT CHECK (emoji IS NULL OR length(emoji) BETWEEN 1 AND 16),
    uploader_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    stored_name TEXT NOT NULL UNIQUE,
    duration_ms INTEGER NOT NULL CHECK (duration_ms BETWEEN 1 AND 5000),
    volume REAL NOT NULL DEFAULT 1.0 CHECK (volume >= 0.0 AND volume <= 1.0),
    created_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER))
);

CREATE INDEX IF NOT EXISTS idx_guild_sounds_guild ON guild_sounds (guild_id, id);
