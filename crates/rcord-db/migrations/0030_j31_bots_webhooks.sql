ALTER TABLE users ADD COLUMN is_bot INTEGER NOT NULL DEFAULT 0 CHECK (is_bot IN (0, 1));

CREATE TABLE IF NOT EXISTS applications (
    id INTEGER PRIMARY KEY NOT NULL,
    owner_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    icon_hash TEXT,
    bot_user_id INTEGER NOT NULL UNIQUE REFERENCES users (id),
    bot_token_hash TEXT NOT NULL UNIQUE,
    intents INTEGER NOT NULL DEFAULT 513,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_applications_owner ON applications (owner_id);

CREATE TABLE IF NOT EXISTS application_commands (
    id INTEGER PRIMARY KEY NOT NULL,
    application_id INTEGER NOT NULL REFERENCES applications (id) ON DELETE CASCADE,
    guild_id INTEGER REFERENCES guilds (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    options_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(options_json))
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_application_commands_scope
    ON application_commands (application_id, IFNULL(guild_id, 0), name);

CREATE INDEX IF NOT EXISTS idx_application_commands_guild ON application_commands (guild_id);

CREATE TABLE IF NOT EXISTS application_installs (
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    application_id INTEGER NOT NULL REFERENCES applications (id) ON DELETE CASCADE,
    role_id INTEGER REFERENCES roles (id) ON DELETE SET NULL,
    installed_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    installed_at INTEGER NOT NULL,
    PRIMARY KEY (guild_id, application_id)
);

CREATE INDEX IF NOT EXISTS idx_application_installs_application ON application_installs (application_id);

CREATE TABLE IF NOT EXISTS webhooks (
    id INTEGER PRIMARY KEY NOT NULL REFERENCES users (id),
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    avatar_hash TEXT,
    token_hash TEXT NOT NULL UNIQUE,
    created_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_webhooks_guild ON webhooks (guild_id);

CREATE TABLE IF NOT EXISTS message_app_data (
    message_id INTEGER PRIMARY KEY NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    application_id INTEGER,
    webhook_id INTEGER,
    author_name TEXT,
    author_avatar TEXT,
    embeds_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(embeds_json)),
    components_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(components_json)),
    interaction_json TEXT CHECK (interaction_json IS NULL OR json_valid(interaction_json))
);
