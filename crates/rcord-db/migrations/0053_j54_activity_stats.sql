CREATE TABLE IF NOT EXISTS activity_stats (
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    game_id TEXT NOT NULL CHECK (game_id LIKE 'rcord:%' AND length(game_id) <= 64),
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    games_played INTEGER NOT NULL DEFAULT 0 CHECK (games_played >= 0),
    wins INTEGER NOT NULL DEFAULT 0 CHECK (wins >= 0 AND wins <= games_played),
    best_score INTEGER,
    updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
    PRIMARY KEY (guild_id, game_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_activity_stats_board ON activity_stats (guild_id, game_id, wins DESC, best_score DESC);

CREATE TABLE IF NOT EXISTS guild_activity_settings (
    guild_id INTEGER PRIMARY KEY NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    stats_enabled INTEGER NOT NULL DEFAULT 1 CHECK (stats_enabled IN (0, 1)),
    updated_at INTEGER NOT NULL CHECK (updated_at >= 0)
);
