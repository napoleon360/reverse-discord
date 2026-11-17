CREATE TABLE IF NOT EXISTS custom_emojis (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 2 AND 32),
    creator_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    animated INTEGER NOT NULL DEFAULT 0 CHECK (animated IN (0, 1)),
    stored_name TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER)),
    UNIQUE (guild_id, name)
);

CREATE INDEX IF NOT EXISTS idx_custom_emojis_guild ON custom_emojis (guild_id, id);

ALTER TABLE guild_members RENAME COLUMN nick TO nickname;
ALTER TABLE guild_members ADD COLUMN guild_avatar_path TEXT;
ALTER TABLE guild_members ADD COLUMN guild_bio TEXT;
ALTER TABLE guild_members ADD COLUMN accent_color INTEGER CHECK (accent_color IS NULL OR accent_color BETWEEN 0 AND 16777215);

ALTER TABLE guilds ADD COLUMN banner_path TEXT;

ALTER TABLE attachments ADD COLUMN duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms > 0);
ALTER TABLE attachments ADD COLUMN waveform TEXT;

CREATE TABLE user_ui_preferences_j12 (
    user_id INTEGER PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    theme TEXT NOT NULL DEFAULT 'dark' CHECK (theme IN ('dark', 'light', 'midnight_obsidian', 'abyssal_cyan', 'crimson_eclipse', 'emerald_forest')),
    font_scale INTEGER NOT NULL DEFAULT 100 CHECK (font_scale IN (90, 100, 110, 125)),
    ptt_enabled INTEGER NOT NULL DEFAULT 0,
    ptt_key TEXT NOT NULL DEFAULT 'Backquote',
    ptt_release_ms INTEGER NOT NULL DEFAULT 200 CHECK (ptt_release_ms BETWEEN 0 AND 500),
    vad_threshold REAL NOT NULL DEFAULT 0.02 CHECK (vad_threshold BETWEEN 0 AND 1),
    accent_color INTEGER CHECK (accent_color IS NULL OR accent_color BETWEEN 0 AND 16777215),
    updated_at INTEGER NOT NULL
);

INSERT INTO user_ui_preferences_j12
    (user_id, theme, font_scale, ptt_enabled, ptt_key, ptt_release_ms, vad_threshold, updated_at)
SELECT user_id, theme, font_scale, ptt_enabled, ptt_key, ptt_release_ms, vad_threshold, updated_at
FROM user_ui_preferences;

DROP TABLE user_ui_preferences;

ALTER TABLE user_ui_preferences_j12 RENAME TO user_ui_preferences;

INSERT OR IGNORE INTO instance_settings (key, value) VALUES ('max_guilds_per_user', '200');
