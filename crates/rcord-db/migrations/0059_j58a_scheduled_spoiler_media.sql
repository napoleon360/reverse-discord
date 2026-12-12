CREATE TABLE scheduled_messages (
    id INTEGER PRIMARY KEY,
    author_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    guild_id INTEGER,
    channel_id INTEGER,
    dm_id INTEGER,
    content TEXT NOT NULL DEFAULT '' CHECK (length(content) <= 4000),
    reply_to INTEGER,
    mention_replied INTEGER NOT NULL DEFAULT 1 CHECK (mention_replied IN (0, 1)),
    silent INTEGER NOT NULL DEFAULT 0 CHECK (silent IN (0, 1)),
    send_at INTEGER NOT NULL,
    retry_at INTEGER,
    status TEXT NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'sending', 'sent', 'failed', 'canceled')),
    failure TEXT CHECK (failure IS NULL OR (length(failure) BETWEEN 1 AND 32 AND failure NOT GLOB '*[^a-z_]*')),
    message_id INTEGER,
    claimed_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK ((channel_id IS NULL) <> (dm_id IS NULL)),
    CHECK (dm_id IS NULL OR guild_id IS NULL)
);

CREATE INDEX scheduled_messages_due ON scheduled_messages (status, send_at);
CREATE INDEX scheduled_messages_author ON scheduled_messages (author_id, status, send_at);

ALTER TABLE attachments ADD COLUMN scheduled_message_id INTEGER
    REFERENCES scheduled_messages (id) ON DELETE SET NULL;

CREATE INDEX attachments_scheduled ON attachments (scheduled_message_id)
    WHERE scheduled_message_id IS NOT NULL;

ALTER TABLE channels ADD COLUMN default_spoiler INTEGER NOT NULL DEFAULT 0
    CHECK (default_spoiler IN (0, 1));

ALTER TABLE messages ADD COLUMN spoiler INTEGER NOT NULL DEFAULT 0
    CHECK (spoiler IN (0, 1));

ALTER TABLE forum_channels ADD COLUMN media INTEGER NOT NULL DEFAULT 0
    CHECK (media IN (0, 1));

ALTER TABLE forum_channels ADD COLUMN require_tag INTEGER NOT NULL DEFAULT 0
    CHECK (require_tag IN (0, 1));
