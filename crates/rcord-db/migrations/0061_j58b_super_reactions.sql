CREATE TABLE message_reactions_burst (
    message_id INTEGER NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    emoji TEXT NOT NULL,
    burst INTEGER NOT NULL DEFAULT 0 CHECK (burst IN (0, 1)),
    PRIMARY KEY (message_id, user_id, emoji, burst)
);

INSERT INTO message_reactions_burst (message_id, user_id, emoji, burst)
    SELECT message_id, user_id, emoji, 0 FROM message_reactions ORDER BY rowid;

DROP TABLE message_reactions;

ALTER TABLE message_reactions_burst RENAME TO message_reactions;

CREATE TABLE dm_message_reactions_burst (
    message_id INTEGER NOT NULL REFERENCES dm_messages (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    emoji TEXT NOT NULL,
    burst INTEGER NOT NULL DEFAULT 0 CHECK (burst IN (0, 1)),
    PRIMARY KEY (message_id, user_id, emoji, burst)
);

INSERT INTO dm_message_reactions_burst (message_id, user_id, emoji, burst)
    SELECT message_id, user_id, emoji, 0 FROM dm_message_reactions ORDER BY rowid;

DROP TABLE dm_message_reactions;

ALTER TABLE dm_message_reactions_burst RENAME TO dm_message_reactions;

CREATE TABLE super_reaction_uses (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    guild_id INTEGER REFERENCES guilds (id) ON DELETE CASCADE,
    used_at INTEGER NOT NULL
);

CREATE INDEX idx_super_reaction_uses_user ON super_reaction_uses (user_id, used_at);

CREATE TABLE guild_super_reactions (
    guild_id INTEGER PRIMARY KEY REFERENCES guilds (id) ON DELETE CASCADE,
    per_hour INTEGER NOT NULL CHECK (per_hour BETWEEN 0 AND 500)
);
