CREATE TABLE automod_rules_j65b (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    enabled INTEGER NOT NULL DEFAULT 1,
    trigger_type TEXT NOT NULL CHECK (trigger_type IN ('keyword', 'link', 'invite', 'mention_spam', 'spam', 'raid', 'ai_policy')),
    trigger_metadata_json TEXT NOT NULL DEFAULT '{}',
    actions_json TEXT NOT NULL DEFAULT '[]',
    exempt_roles_json TEXT NOT NULL DEFAULT '[]',
    exempt_channels_json TEXT NOT NULL DEFAULT '[]',
    creator_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    outside_ack INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

INSERT INTO automod_rules_j65b (id, guild_id, name, enabled, trigger_type, trigger_metadata_json, actions_json, exempt_roles_json, exempt_channels_json, creator_id, created_at, updated_at)
SELECT id, guild_id, name, enabled, trigger_type, trigger_metadata_json, actions_json, exempt_roles_json, exempt_channels_json, creator_id, created_at, updated_at
FROM automod_rules;

DROP TABLE automod_rules;

ALTER TABLE automod_rules_j65b RENAME TO automod_rules;

CREATE INDEX IF NOT EXISTS idx_automod_rules_guild ON automod_rules (guild_id, id);

ALTER TABLE automod_alerts ADD COLUMN deleted INTEGER NOT NULL DEFAULT 0 CHECK (deleted IN (0, 1));
ALTER TABLE automod_alerts ADD COLUMN confidence INTEGER CHECK (confidence BETWEEN 0 AND 100);
ALTER TABLE automod_alerts ADD COLUMN reason TEXT CHECK (length(reason) <= 200);
ALTER TABLE automod_alerts ADD COLUMN source_message_id INTEGER;
ALTER TABLE automod_alerts ADD COLUMN false_positive INTEGER NOT NULL DEFAULT 0 CHECK (false_positive IN (0, 1));

CREATE INDEX idx_automod_alerts_false_positive ON automod_alerts (rule_id) WHERE false_positive = 1;
