ALTER TABLE users ADD COLUMN is_official INTEGER NOT NULL DEFAULT 0 CHECK (is_official IN (0, 1));

CREATE TABLE IF NOT EXISTS official_bot_optouts (
    guild_id INTEGER PRIMARY KEY NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    opted_out_by INTEGER,
    opted_out_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS dm_message_app_data (
    message_id INTEGER PRIMARY KEY NOT NULL REFERENCES dm_messages (id) ON DELETE CASCADE,
    application_id INTEGER,
    embeds_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(embeds_json)),
    components_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(components_json)),
    interaction_json TEXT CHECK (interaction_json IS NULL OR json_valid(interaction_json))
);

ALTER TABLE application_commands ADD COLUMN contexts INTEGER NOT NULL DEFAULT 1 CHECK (contexts BETWEEN 1 AND 3);
