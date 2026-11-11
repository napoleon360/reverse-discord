ALTER TABLE users ADD COLUMN bio TEXT;
ALTER TABLE users ADD COLUMN custom_status TEXT;
ALTER TABLE users ADD COLUMN banner_path TEXT;

ALTER TABLE guilds ADD COLUMN icon_path TEXT;

ALTER TABLE roles ADD COLUMN color INTEGER NOT NULL DEFAULT 0;
ALTER TABLE roles ADD COLUMN hoist INTEGER NOT NULL DEFAULT 0;

ALTER TABLE messages ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS idx_messages_pinned ON messages (channel_id, id DESC) WHERE pinned = 1;
CREATE INDEX IF NOT EXISTS idx_roles_guild ON roles (guild_id, position DESC);

CREATE TABLE IF NOT EXISTS relationships (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    target_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('pending_out', 'pending_in', 'friend', 'blocked')),
    PRIMARY KEY (user_id, target_id)
);

CREATE INDEX IF NOT EXISTS idx_relationships_target ON relationships (target_id);

CREATE TABLE IF NOT EXISTS dm_channels (
    id INTEGER PRIMARY KEY NOT NULL,
    is_group INTEGER NOT NULL DEFAULT 0,
    name TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS dm_recipients (
    dm_id INTEGER NOT NULL REFERENCES dm_channels (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (dm_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_dm_recipients_user ON dm_recipients (user_id);

CREATE TABLE IF NOT EXISTS dm_messages (
    id INTEGER PRIMARY KEY NOT NULL,
    dm_id INTEGER NOT NULL REFERENCES dm_channels (id) ON DELETE CASCADE,
    author_id INTEGER NOT NULL REFERENCES users (id),
    content TEXT NOT NULL,
    edited INTEGER NOT NULL DEFAULT 0,
    deleted INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_dm_messages_dm ON dm_messages (dm_id, id DESC);

CREATE TABLE IF NOT EXISTS message_reactions (
    message_id INTEGER NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    emoji TEXT NOT NULL,
    PRIMARY KEY (message_id, user_id, emoji)
);

CREATE TABLE IF NOT EXISTS channel_overwrites (
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    target_id INTEGER NOT NULL,
    target_kind TEXT NOT NULL CHECK (target_kind IN ('role', 'member')),
    allow_bits INTEGER NOT NULL DEFAULT 0,
    deny_bits INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (channel_id, target_id)
);

CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(content, message_id UNINDEXED, channel_id UNINDEXED);

INSERT INTO messages_fts (rowid, content, message_id, channel_id)
SELECT id, content, id, channel_id FROM messages WHERE deleted = 0;

CREATE TRIGGER IF NOT EXISTS messages_fts_after_insert AFTER INSERT ON messages
WHEN new.deleted = 0
BEGIN
    INSERT INTO messages_fts (rowid, content, message_id, channel_id)
    VALUES (new.id, new.content, new.id, new.channel_id);
END;

CREATE TRIGGER IF NOT EXISTS messages_fts_after_update AFTER UPDATE OF content, deleted, channel_id ON messages
BEGIN
    DELETE FROM messages_fts WHERE rowid = old.id;
    INSERT INTO messages_fts (rowid, content, message_id, channel_id)
    SELECT new.id, new.content, new.id, new.channel_id WHERE new.deleted = 0;
END;

CREATE TRIGGER IF NOT EXISTS messages_fts_after_delete AFTER DELETE ON messages
BEGIN
    DELETE FROM messages_fts WHERE rowid = old.id;
END;
