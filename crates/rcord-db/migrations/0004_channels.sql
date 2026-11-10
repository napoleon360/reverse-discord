CREATE TABLE IF NOT EXISTS channels (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('text', 'voice', 'category')),
    parent_id INTEGER REFERENCES channels (id) ON DELETE SET NULL,
    position INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_channels_guild ON channels (guild_id, position);
