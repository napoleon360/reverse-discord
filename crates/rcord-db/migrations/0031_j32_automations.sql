CREATE TABLE IF NOT EXISTS guild_automations (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    trigger_kind TEXT NOT NULL CHECK (trigger_kind IN ('member_join', 'slash_command', 'keyword_match', 'reaction_add')),
    trigger_config_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(trigger_config_json)),
    actions_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(actions_json)),
    created_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_guild_automations_guild ON guild_automations (guild_id, trigger_kind);

CREATE UNIQUE INDEX IF NOT EXISTS idx_guild_automations_command
    ON guild_automations (guild_id, json_extract(trigger_config_json, '$.name'))
    WHERE trigger_kind = 'slash_command';

CREATE TABLE IF NOT EXISTS automation_identities (
    guild_id INTEGER PRIMARY KEY NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL UNIQUE REFERENCES users (id)
);

ALTER TABLE message_app_data ADD COLUMN automation_id INTEGER;
