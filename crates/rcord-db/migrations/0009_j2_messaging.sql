CREATE TABLE IF NOT EXISTS channel_read_states (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    last_read_message_id INTEGER NOT NULL DEFAULT 0,
    mention_count INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, channel_id)
);

CREATE INDEX IF NOT EXISTS idx_channel_read_states_channel ON channel_read_states (channel_id);

CREATE TABLE IF NOT EXISTS dm_read_states (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    dm_id INTEGER NOT NULL REFERENCES dm_channels (id) ON DELETE CASCADE,
    last_read_message_id INTEGER NOT NULL DEFAULT 0,
    unread_count INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, dm_id)
);

CREATE INDEX IF NOT EXISTS idx_dm_read_states_dm ON dm_read_states (dm_id);

INSERT OR IGNORE INTO channel_read_states (user_id, channel_id, last_read_message_id, mention_count)
SELECT gm.user_id, c.id, COALESCE((SELECT MAX(m.id) FROM messages m WHERE m.channel_id = c.id), 0), 0
FROM channels c
JOIN guild_members gm ON gm.guild_id = c.guild_id
WHERE c.kind = 'text';

INSERT OR IGNORE INTO dm_read_states (user_id, dm_id, last_read_message_id, unread_count)
SELECT r.user_id, r.dm_id, COALESCE((SELECT MAX(m.id) FROM dm_messages m WHERE m.dm_id = r.dm_id), 0), 0
FROM dm_recipients r;

ALTER TABLE messages ADD COLUMN mention_everyone INTEGER NOT NULL DEFAULT 0;

ALTER TABLE dm_messages ADD COLUMN reply_to_id INTEGER REFERENCES dm_messages (id) ON DELETE SET NULL;
ALTER TABLE dm_messages ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
ALTER TABLE dm_messages ADD COLUMN mention_everyone INTEGER NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS idx_dm_messages_pinned ON dm_messages (dm_id, id DESC) WHERE pinned = 1;

CREATE TABLE IF NOT EXISTS dm_message_reactions (
    message_id INTEGER NOT NULL REFERENCES dm_messages (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    emoji TEXT NOT NULL,
    PRIMARY KEY (message_id, user_id, emoji)
);

CREATE TABLE IF NOT EXISTS message_mentions (
    message_id INTEGER NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (message_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_message_mentions_user ON message_mentions (user_id);

CREATE TABLE IF NOT EXISTS message_role_mentions (
    message_id INTEGER NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    role_id INTEGER NOT NULL,
    PRIMARY KEY (message_id, role_id)
);

CREATE TABLE IF NOT EXISTS dm_message_mentions (
    message_id INTEGER NOT NULL REFERENCES dm_messages (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (message_id, user_id)
);

CREATE TABLE attachments_j2 (
    id INTEGER PRIMARY KEY NOT NULL,
    message_id INTEGER REFERENCES messages (id) ON DELETE CASCADE,
    dm_message_id INTEGER REFERENCES dm_messages (id) ON DELETE CASCADE,
    uploader_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    filename TEXT NOT NULL,
    stored_name TEXT NOT NULL,
    content_type TEXT,
    size_bytes INTEGER NOT NULL,
    width INTEGER,
    height INTEGER,
    thumb_path TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    CHECK (message_id IS NULL OR dm_message_id IS NULL)
);

INSERT INTO attachments_j2 (id, message_id, uploader_id, filename, stored_name, content_type, size_bytes)
SELECT a.id, a.message_id, m.author_id, a.filename, a.stored_name, NULL, a.size_bytes
FROM attachments a
JOIN messages m ON m.id = a.message_id;

DROP TABLE attachments;

ALTER TABLE attachments_j2 RENAME TO attachments;

CREATE INDEX IF NOT EXISTS idx_attachments_message ON attachments (message_id);
CREATE INDEX IF NOT EXISTS idx_attachments_dm_message ON attachments (dm_message_id);
CREATE INDEX IF NOT EXISTS idx_attachments_pending ON attachments (uploader_id, created_at)
    WHERE message_id IS NULL AND dm_message_id IS NULL;
