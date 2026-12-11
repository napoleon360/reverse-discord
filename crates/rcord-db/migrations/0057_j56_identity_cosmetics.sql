ALTER TABLE guilds ADD COLUMN tag_text TEXT CHECK (tag_text IS NULL OR (length(tag_text) BETWEEN 2 AND 4 AND tag_text NOT GLOB '*[^A-Za-z0-9]*'));

ALTER TABLE guilds ADD COLUMN tag_badge TEXT CHECK (tag_badge IS NULL OR length(tag_badge) BETWEEN 1 AND 32);

ALTER TABLE guilds ADD COLUMN tag_color INTEGER CHECK (tag_color IS NULL OR tag_color BETWEEN 0 AND 16777215);

CREATE TABLE IF NOT EXISTS decoration_assets (
    id INTEGER PRIMARY KEY NOT NULL,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 64),
    stored_name TEXT NOT NULL UNIQUE,
    still_name TEXT NOT NULL UNIQUE,
    animated INTEGER NOT NULL DEFAULT 0 CHECK (animated IN (0, 1)),
    width INTEGER NOT NULL CHECK (width BETWEEN 1 AND 512),
    height INTEGER NOT NULL CHECK (height BETWEEN 1 AND 512),
    uploader_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER))
);

ALTER TABLE users ADD COLUMN active_tag_guild_id INTEGER REFERENCES guilds (id) ON DELETE SET NULL;

ALTER TABLE users ADD COLUMN profile_frame TEXT CHECK (profile_frame IS NULL OR length(profile_frame) BETWEEN 1 AND 32);

ALTER TABLE users ADD COLUMN name_font TEXT CHECK (name_font IS NULL OR name_font IN ('default', 'mono', 'serif', 'condensed', 'rounded'));

ALTER TABLE users ADD COLUMN name_color INTEGER CHECK (name_color IS NULL OR name_color BETWEEN 0 AND 16777215);

ALTER TABLE users ADD COLUMN name_gradient INTEGER CHECK (name_gradient IS NULL OR name_gradient BETWEEN 0 AND 16777215);

ALTER TABLE users ADD COLUMN custom_decoration_id INTEGER REFERENCES decoration_assets (id) ON DELETE SET NULL;

ALTER TABLE users ADD COLUMN badge_layout_json TEXT CHECK (badge_layout_json IS NULL OR length(badge_layout_json) <= 2048);

ALTER TABLE users ADD COLUMN entrance_builtin TEXT CHECK (entrance_builtin IS NULL OR length(entrance_builtin) BETWEEN 1 AND 32);

ALTER TABLE users ADD COLUMN entrance_sound_id INTEGER REFERENCES guild_sounds (id) ON DELETE SET NULL;

ALTER TABLE guild_members ADD COLUMN entrance_builtin TEXT CHECK (entrance_builtin IS NULL OR length(entrance_builtin) BETWEEN 1 AND 32);

ALTER TABLE guild_members ADD COLUMN entrance_sound_id INTEGER REFERENCES guild_sounds (id) ON DELETE SET NULL;

ALTER TABLE user_ui_preferences ADD COLUMN app_icon TEXT CHECK (app_icon IS NULL OR app_icon IN ('classic', 'aurora', 'ember', 'forest', 'night', 'petal'));

ALTER TABLE user_ui_preferences ADD COLUMN typing_indicator TEXT CHECK (typing_indicator IS NULL OR typing_indicator IN ('dots', 'wave', 'bar', 'keyboard'));

CREATE INDEX IF NOT EXISTS idx_users_active_tag ON users (active_tag_guild_id) WHERE active_tag_guild_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_users_custom_decoration ON users (custom_decoration_id) WHERE custom_decoration_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_users_entrance_sound ON users (entrance_sound_id) WHERE entrance_sound_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_guild_members_entrance_sound ON guild_members (entrance_sound_id) WHERE entrance_sound_id IS NOT NULL;

UPDATE roles SET permissions = permissions | 8388608 WHERE (permissions & 16) != 0;
