CREATE TABLE guild_stickers (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    tags TEXT NOT NULL DEFAULT '',
    format TEXT NOT NULL CHECK (format IN ('png', 'apng', 'webp', 'gif')),
    size_bytes INTEGER NOT NULL,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    creator_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (guild_id, name)
);

CREATE INDEX idx_guild_stickers_guild ON guild_stickers (guild_id);

CREATE TABLE message_stickers (
    message_id INTEGER NOT NULL,
    position INTEGER NOT NULL,
    sticker_id INTEGER NOT NULL REFERENCES guild_stickers (id) ON DELETE CASCADE,
    PRIMARY KEY (message_id, position)
);

CREATE INDEX idx_message_stickers_sticker ON message_stickers (sticker_id);

CREATE TABLE message_forwards (
    message_id INTEGER PRIMARY KEY NOT NULL,
    source_kind TEXT NOT NULL CHECK (source_kind IN ('channel', 'dm')),
    source_guild_id INTEGER,
    source_channel_id INTEGER NOT NULL,
    source_message_id INTEGER NOT NULL,
    source_author_id INTEGER,
    author_name TEXT NOT NULL,
    content TEXT NOT NULL,
    attachment_count INTEGER NOT NULL DEFAULT 0
);

CREATE TRIGGER message_extras_gone AFTER DELETE ON messages
BEGIN
    DELETE FROM message_stickers WHERE message_id = OLD.id;
    DELETE FROM message_forwards WHERE message_id = OLD.id;
END;

CREATE TRIGGER dm_message_extras_gone AFTER DELETE ON dm_messages
BEGIN
    DELETE FROM message_stickers WHERE message_id = OLD.id;
    DELETE FROM message_forwards WHERE message_id = OLD.id;
END;

CREATE TABLE user_gif_favorites (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    attachment_id INTEGER,
    media_url TEXT,
    title TEXT NOT NULL DEFAULT '',
    width INTEGER NOT NULL DEFAULT 0,
    height INTEGER NOT NULL DEFAULT 0,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, key),
    CHECK ((attachment_id IS NULL) <> (media_url IS NULL))
);
