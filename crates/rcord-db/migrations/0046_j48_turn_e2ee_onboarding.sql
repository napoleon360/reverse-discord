ALTER TABLE attachments ADD COLUMN encrypted INTEGER NOT NULL DEFAULT 0 CHECK (encrypted IN (0, 1));

ALTER TABLE attachments ADD COLUMN animated INTEGER NOT NULL DEFAULT 0 CHECK (animated IN (0, 1));

CREATE TABLE automod_rules_j48 (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    enabled INTEGER NOT NULL DEFAULT 1,
    trigger_type TEXT NOT NULL CHECK (trigger_type IN ('keyword', 'link', 'invite', 'mention_spam', 'spam', 'raid')),
    trigger_metadata_json TEXT NOT NULL DEFAULT '{}',
    actions_json TEXT NOT NULL DEFAULT '[]',
    exempt_roles_json TEXT NOT NULL DEFAULT '[]',
    exempt_channels_json TEXT NOT NULL DEFAULT '[]',
    creator_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

INSERT INTO automod_rules_j48 (id, guild_id, name, enabled, trigger_type, trigger_metadata_json, actions_json, exempt_roles_json, exempt_channels_json, creator_id, created_at, updated_at)
SELECT id, guild_id, name, enabled, trigger_type, trigger_metadata_json, actions_json, exempt_roles_json, exempt_channels_json, creator_id, created_at, updated_at
FROM automod_rules;

DROP TABLE automod_rules;

ALTER TABLE automod_rules_j48 RENAME TO automod_rules;

CREATE INDEX IF NOT EXISTS idx_automod_rules_guild ON automod_rules (guild_id, id);

CREATE TABLE guild_raid_states (
    guild_id INTEGER PRIMARY KEY NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    rule_id INTEGER,
    started_at INTEGER NOT NULL,
    since INTEGER NOT NULL,
    until INTEGER NOT NULL,
    joins INTEGER NOT NULL DEFAULT 0 CHECK (joins >= 0),
    pause_invites INTEGER NOT NULL DEFAULT 0 CHECK (pause_invites IN (0, 1)),
    hold_newcomers INTEGER NOT NULL DEFAULT 0 CHECK (hold_newcomers IN (0, 1)),
    CHECK (since <= started_at AND started_at <= until)
);

CREATE TABLE guild_onboarding (
    guild_id INTEGER PRIMARY KEY NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    prompts_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(prompts_json) AND length(prompts_json) <= 65536),
    default_channels_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(default_channels_json) AND length(default_channels_json) <= 4096),
    editor_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE guild_onboarding_answers (
    guild_id INTEGER NOT NULL,
    user_id INTEGER NOT NULL,
    option_ids_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(option_ids_json) AND length(option_ids_json) <= 4096),
    granted_roles_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(granted_roles_json) AND length(granted_roles_json) <= 4096),
    completed_at INTEGER NOT NULL,
    PRIMARY KEY (guild_id, user_id),
    FOREIGN KEY (guild_id, user_id) REFERENCES guild_members (guild_id, user_id) ON DELETE CASCADE
);

CREATE TABLE instance_gifs (
    id INTEGER PRIMARY KEY NOT NULL,
    uploader_id INTEGER REFERENCES users (id) ON DELETE CASCADE,
    title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 100),
    title_key TEXT NOT NULL,
    tags_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(tags_json) AND length(tags_json) <= 512),
    stored_name TEXT NOT NULL UNIQUE,
    content_type TEXT NOT NULL CHECK (content_type IN ('image/gif', 'image/webp')),
    width INTEGER NOT NULL CHECK (width > 0),
    height INTEGER NOT NULL CHECK (height > 0),
    size_bytes INTEGER NOT NULL CHECK (size_bytes > 0),
    uses INTEGER NOT NULL DEFAULT 0 CHECK (uses >= 0),
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_instance_gifs_uploader ON instance_gifs (uploader_id, id);

CREATE INDEX IF NOT EXISTS idx_instance_gifs_popular ON instance_gifs (uses DESC, id DESC);
