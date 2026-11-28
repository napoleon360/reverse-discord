CREATE TABLE user_notification_settings_j40 (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    scope_type TEXT NOT NULL CHECK (scope_type IN ('global', 'guild', 'channel', 'dm')),
    scope_id INTEGER NOT NULL DEFAULT 0,
    level TEXT NOT NULL CHECK (level IN ('all', 'mentions', 'nothing')),
    muted_until INTEGER,
    suppress_everyone INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, scope_type, scope_id),
    CHECK ((scope_type = 'global') = (scope_id = 0))
);

INSERT INTO user_notification_settings_j40
    (user_id, scope_type, scope_id, level, muted_until, suppress_everyone)
SELECT user_id, scope_type, scope_id, level, muted_until, suppress_everyone
FROM user_notification_settings;

DROP TABLE user_notification_settings;

ALTER TABLE user_notification_settings_j40 RENAME TO user_notification_settings;

CREATE INDEX IF NOT EXISTS idx_user_notification_settings_muted
    ON user_notification_settings (muted_until)
    WHERE muted_until IS NOT NULL;

CREATE TABLE IF NOT EXISTS dm_closures (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    dm_id INTEGER NOT NULL REFERENCES dm_channels (id) ON DELETE CASCADE,
    closed_through INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, dm_id)
);
