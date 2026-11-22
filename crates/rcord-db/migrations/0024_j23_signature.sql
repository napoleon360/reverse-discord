ALTER TABLE messages ADD COLUMN silent INTEGER NOT NULL DEFAULT 0 CHECK (silent IN (0, 1));
ALTER TABLE messages ADD COLUMN expires_at INTEGER;
ALTER TABLE dm_messages ADD COLUMN silent INTEGER NOT NULL DEFAULT 0 CHECK (silent IN (0, 1));
ALTER TABLE dm_messages ADD COLUMN expires_at INTEGER;

CREATE INDEX IF NOT EXISTS idx_messages_expiry ON messages (expires_at) WHERE expires_at IS NOT NULL AND deleted = 0;
CREATE INDEX IF NOT EXISTS idx_dm_messages_expiry ON dm_messages (expires_at) WHERE expires_at IS NOT NULL AND deleted = 0;
CREATE INDEX IF NOT EXISTS idx_messages_everyone ON messages (channel_id, id DESC) WHERE mention_everyone = 1;
CREATE INDEX IF NOT EXISTS idx_dm_message_mentions_user ON dm_message_mentions (user_id);
CREATE INDEX IF NOT EXISTS idx_message_role_mentions_role ON message_role_mentions (role_id, message_id);

CREATE TABLE IF NOT EXISTS message_reminders (
    id INTEGER PRIMARY KEY NOT NULL,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    guild_id INTEGER REFERENCES guilds (id) ON DELETE CASCADE,
    channel_id INTEGER REFERENCES channels (id) ON DELETE CASCADE,
    dm_id INTEGER REFERENCES dm_channels (id) ON DELETE CASCADE,
    message_id INTEGER NOT NULL,
    note TEXT CHECK (note IS NULL OR length(note) BETWEEN 1 AND 256),
    remind_at INTEGER NOT NULL,
    fired INTEGER NOT NULL DEFAULT 0 CHECK (fired IN (0, 1)),
    created_at INTEGER NOT NULL,
    CHECK ((channel_id IS NULL) <> (dm_id IS NULL)),
    CHECK ((channel_id IS NULL) = (guild_id IS NULL))
);

CREATE INDEX IF NOT EXISTS idx_message_reminders_due ON message_reminders (remind_at) WHERE fired = 0;
CREATE INDEX IF NOT EXISTS idx_message_reminders_user ON message_reminders (user_id, remind_at);
CREATE INDEX IF NOT EXISTS idx_message_reminders_message ON message_reminders (message_id);
