ALTER TABLE users ADD COLUMN is_system INTEGER NOT NULL DEFAULT 0 CHECK (is_system IN (0, 1));

CREATE UNIQUE INDEX IF NOT EXISTS idx_users_single_system ON users (is_system) WHERE is_system = 1;

ALTER TABLE dm_messages ADD COLUMN system_notice_kind TEXT
    CHECK (system_notice_kind IS NULL OR system_notice_kind IN ('security', 'announcement', 'moderation', 'export'));

ALTER TABLE user_ui_preferences ADD COLUMN receive_system_announcements INTEGER NOT NULL DEFAULT 1
    CHECK (receive_system_announcements IN (0, 1));

CREATE TABLE IF NOT EXISTS system_announcements (
    id INTEGER PRIMARY KEY NOT NULL,
    author_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    severity TEXT NOT NULL CHECK (severity IN ('info', 'maintenance', 'security')),
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    target_user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    recipient_count INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_system_announcements_created ON system_announcements (created_at);
