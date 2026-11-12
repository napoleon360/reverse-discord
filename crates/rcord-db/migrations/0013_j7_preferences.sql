CREATE TABLE IF NOT EXISTS user_notification_settings (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    scope_type TEXT NOT NULL CHECK (scope_type IN ('global', 'guild', 'channel')),
    scope_id INTEGER NOT NULL DEFAULT 0,
    level TEXT NOT NULL CHECK (level IN ('all', 'mentions', 'nothing')),
    muted_until INTEGER,
    suppress_everyone INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, scope_type, scope_id),
    CHECK ((scope_type = 'global') = (scope_id = 0))
);

CREATE TABLE IF NOT EXISTS user_ui_preferences (
    user_id INTEGER PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    theme TEXT NOT NULL DEFAULT 'dark' CHECK (theme IN ('dark', 'light')),
    font_scale INTEGER NOT NULL DEFAULT 100 CHECK (font_scale IN (90, 100, 110, 125)),
    ptt_enabled INTEGER NOT NULL DEFAULT 0,
    ptt_key TEXT NOT NULL DEFAULT 'Backquote',
    ptt_release_ms INTEGER NOT NULL DEFAULT 200 CHECK (ptt_release_ms BETWEEN 0 AND 500),
    vad_threshold REAL NOT NULL DEFAULT 0.02 CHECK (vad_threshold BETWEEN 0 AND 1),
    updated_at INTEGER NOT NULL
);
