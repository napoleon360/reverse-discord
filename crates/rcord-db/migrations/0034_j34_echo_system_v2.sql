ALTER TABLE user_ui_preferences ADD COLUMN onboarding_completed INTEGER NOT NULL DEFAULT 0 CHECK (onboarding_completed IN (0, 1));

ALTER TABLE user_ui_preferences ADD COLUMN last_seen_server_version TEXT;

INSERT OR IGNORE INTO user_ui_preferences (user_id, updated_at)
SELECT id, 0 FROM users WHERE is_system = 0 AND is_bot = 0 AND deleted_at IS NULL;

UPDATE user_ui_preferences SET onboarding_completed = 1, last_seen_server_version = '0.0.0';

CREATE TABLE IF NOT EXISTS user_afk (
    user_id INTEGER PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    reason TEXT NOT NULL DEFAULT '' CHECK (length(reason) <= 120),
    since INTEGER NOT NULL,
    previous_status TEXT
);

CREATE TABLE IF NOT EXISTS user_voice_stats (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    day INTEGER NOT NULL,
    seconds INTEGER NOT NULL DEFAULT 0 CHECK (seconds >= 0),
    PRIMARY KEY (user_id, day)
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS system_notice_cards (
    message_id INTEGER PRIMARY KEY NOT NULL REFERENCES dm_messages (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('login_alert', 'health_report', 'changelog')),
    session_id INTEGER,
    state TEXT CHECK (state IS NULL OR state IN ('pending', 'acknowledged', 'revoked')),
    data_json TEXT NOT NULL DEFAULT '{}',
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_system_notice_cards_user ON system_notice_cards (user_id);

CREATE INDEX IF NOT EXISTS idx_messages_author_recent ON messages (author_id, id) WHERE deleted = 0;

CREATE INDEX IF NOT EXISTS idx_dm_messages_author_recent ON dm_messages (author_id, id) WHERE deleted = 0;
