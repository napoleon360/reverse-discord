CREATE TABLE IF NOT EXISTS user_activity_time (
    user_id INTEGER PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    voice_secs INTEGER NOT NULL DEFAULT 0 CHECK (voice_secs >= 0),
    stream_secs INTEGER NOT NULL DEFAULT 0 CHECK (stream_secs >= 0),
    game_secs INTEGER NOT NULL DEFAULT 0 CHECK (game_secs >= 0),
    updated_at INTEGER NOT NULL CHECK (updated_at >= 0)
);

ALTER TABLE users ADD COLUMN hide_activity_badges INTEGER NOT NULL DEFAULT 0 CHECK (hide_activity_badges IN (0, 1));
