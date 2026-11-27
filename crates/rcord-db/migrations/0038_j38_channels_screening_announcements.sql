ALTER TABLE channels ADD COLUMN voice_status TEXT NOT NULL DEFAULT '' CHECK (length(voice_status) <= 80);

ALTER TABLE channels ADD COLUMN is_temp_voice_generator INTEGER NOT NULL DEFAULT 0 CHECK (is_temp_voice_generator IN (0, 1));

ALTER TABLE channels ADD COLUMN is_announcement INTEGER NOT NULL DEFAULT 0 CHECK (is_announcement IN (0, 1));

CREATE TABLE temp_voice_channels (
    channel_id INTEGER PRIMARY KEY NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    generator_id INTEGER REFERENCES channels (id) ON DELETE SET NULL,
    owner_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL
);

CREATE INDEX idx_temp_voice_channels_owner ON temp_voice_channels (guild_id, owner_id);

CREATE TABLE user_guild_channel_prefs (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    hide_muted_channels INTEGER NOT NULL DEFAULT 0 CHECK (hide_muted_channels IN (0, 1)),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, guild_id)
);

CREATE TABLE guild_screening (
    guild_id INTEGER PRIMARY KEY NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 300),
    rules_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(rules_json) AND json_type(rules_json) = 'array' AND json_array_length(rules_json) <= 16),
    updated_at INTEGER NOT NULL
);

CREATE TABLE guild_screening_pending (
    guild_id INTEGER NOT NULL,
    user_id INTEGER NOT NULL,
    joined_at INTEGER NOT NULL,
    PRIMARY KEY (guild_id, user_id),
    FOREIGN KEY (guild_id, user_id) REFERENCES guild_members (guild_id, user_id) ON DELETE CASCADE
);

CREATE TRIGGER trg_guild_screening_on_join
AFTER INSERT ON guild_members
WHEN EXISTS (SELECT 1 FROM guild_screening s WHERE s.guild_id = NEW.guild_id AND s.enabled = 1)
    AND NOT EXISTS (SELECT 1 FROM guilds g WHERE g.id = NEW.guild_id AND g.owner_id = NEW.user_id)
    AND NOT EXISTS (SELECT 1 FROM users u WHERE u.id = NEW.user_id AND (u.is_bot = 1 OR u.is_system = 1))
BEGIN
    INSERT OR IGNORE INTO guild_screening_pending (guild_id, user_id, joined_at)
    VALUES (NEW.guild_id, NEW.user_id, CAST(strftime('%s', 'now') AS INTEGER));
END;

CREATE TABLE channel_follows (
    id INTEGER PRIMARY KEY NOT NULL,
    source_channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    target_channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    target_guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    created_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (source_channel_id, target_channel_id)
);

CREATE INDEX idx_channel_follows_target ON channel_follows (target_guild_id);

CREATE TABLE announcement_publications (
    message_id INTEGER PRIMARY KEY NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    published_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    published_at INTEGER NOT NULL,
    delivered INTEGER NOT NULL DEFAULT 0
);

ALTER TABLE message_app_data ADD COLUMN follow_id INTEGER;
