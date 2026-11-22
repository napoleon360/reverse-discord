ALTER TABLE dm_channels ADD COLUMN owner_id INTEGER REFERENCES users (id) ON DELETE SET NULL;

ALTER TABLE dm_channels ADD COLUMN icon_path TEXT;

ALTER TABLE user_ui_preferences ADD COLUMN dm_privacy TEXT NOT NULL DEFAULT 'guild_members' CHECK (dm_privacy IN ('everyone', 'guild_members', 'friends_only'));

ALTER TABLE user_ui_preferences ADD COLUMN friend_request_privacy TEXT NOT NULL DEFAULT 'everyone' CHECK (friend_request_privacy IN ('everyone', 'guild_members', 'none'));

CREATE TABLE IF NOT EXISTS user_notes (
    owner_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    target_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    note TEXT NOT NULL CHECK (length(note) BETWEEN 1 AND 256),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (owner_id, target_id)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_user_notes_target ON user_notes (target_id);

ALTER TABLE roles ADD COLUMN mentionable INTEGER NOT NULL DEFAULT 1;

CREATE TABLE IF NOT EXISTS threads (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    parent_channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    starter_message_id INTEGER REFERENCES messages (id) ON DELETE SET NULL,
    creator_id INTEGER NOT NULL REFERENCES users (id),
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    archived INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_threads_starter ON threads (starter_message_id) WHERE starter_message_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_threads_parent ON threads (parent_channel_id, archived, id DESC);

ALTER TABLE messages ADD COLUMN thread_id INTEGER REFERENCES threads (id) ON DELETE CASCADE;

CREATE INDEX IF NOT EXISTS idx_messages_thread ON messages (thread_id, id DESC) WHERE thread_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS guild_events (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    channel_id INTEGER REFERENCES channels (id) ON DELETE SET NULL,
    creator_id INTEGER NOT NULL REFERENCES users (id),
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 1000),
    starts_at INTEGER NOT NULL,
    ends_at INTEGER,
    status TEXT NOT NULL DEFAULT 'scheduled' CHECK (status IN ('scheduled', 'active', 'completed', 'canceled')),
    created_at INTEGER NOT NULL,
    CHECK (ends_at IS NULL OR ends_at > starts_at)
);

CREATE INDEX IF NOT EXISTS idx_guild_events_guild ON guild_events (guild_id, starts_at);

CREATE TABLE IF NOT EXISTS guild_event_rsvps (
    event_id INTEGER NOT NULL REFERENCES guild_events (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (event_id, user_id)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_guild_event_rsvps_user ON guild_event_rsvps (user_id);
