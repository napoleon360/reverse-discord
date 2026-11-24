ALTER TABLE user_ui_preferences ADD COLUMN guild_folders_json TEXT NOT NULL DEFAULT '[]';

CREATE TABLE IF NOT EXISTS forum_channels (
    channel_id INTEGER PRIMARY KEY NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    auto_archive_secs INTEGER NOT NULL DEFAULT 259200 CHECK (auto_archive_secs IN (86400, 259200, 604800))
);

CREATE TABLE IF NOT EXISTS forum_tags (
    id INTEGER PRIMARY KEY NOT NULL,
    channel_id INTEGER NOT NULL REFERENCES forum_channels (channel_id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 20),
    emoji TEXT,
    moderated INTEGER NOT NULL DEFAULT 0,
    position INTEGER NOT NULL DEFAULT 0
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_forum_tags_name ON forum_tags (channel_id, name);

CREATE TABLE IF NOT EXISTS forum_posts (
    thread_id INTEGER PRIMARY KEY NOT NULL REFERENCES threads (id) ON DELETE CASCADE,
    channel_id INTEGER NOT NULL REFERENCES forum_channels (channel_id) ON DELETE CASCADE,
    pinned INTEGER NOT NULL DEFAULT 0,
    locked INTEGER NOT NULL DEFAULT 0,
    last_activity_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_forum_posts_activity ON forum_posts (channel_id, pinned DESC, last_activity_at DESC);

CREATE TABLE IF NOT EXISTS forum_post_tags (
    thread_id INTEGER NOT NULL REFERENCES forum_posts (thread_id) ON DELETE CASCADE,
    tag_id INTEGER NOT NULL REFERENCES forum_tags (id) ON DELETE CASCADE,
    PRIMARY KEY (thread_id, tag_id)
);

CREATE INDEX IF NOT EXISTS idx_forum_post_tags_tag ON forum_post_tags (tag_id, thread_id);

CREATE TABLE IF NOT EXISTS automod_rules (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    enabled INTEGER NOT NULL DEFAULT 1,
    trigger_type TEXT NOT NULL CHECK (trigger_type IN ('keyword', 'link', 'invite', 'mention_spam')),
    trigger_metadata_json TEXT NOT NULL DEFAULT '{}',
    actions_json TEXT NOT NULL DEFAULT '[]',
    exempt_roles_json TEXT NOT NULL DEFAULT '[]',
    exempt_channels_json TEXT NOT NULL DEFAULT '[]',
    creator_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_automod_rules_guild ON automod_rules (guild_id, id);

CREATE TABLE IF NOT EXISTS automod_alerts (
    message_id INTEGER PRIMARY KEY NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    rule_id INTEGER NOT NULL,
    rule_name TEXT NOT NULL,
    trigger_type TEXT NOT NULL,
    channel_id INTEGER NOT NULL,
    matched TEXT,
    blocked INTEGER NOT NULL DEFAULT 0,
    timeout_secs INTEGER
);
