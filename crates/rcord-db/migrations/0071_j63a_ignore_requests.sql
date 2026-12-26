CREATE TABLE user_ignores (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    target_user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL CHECK (created_at >= 0),
    PRIMARY KEY (user_id, target_user_id),
    CHECK (user_id <> target_user_id)
) WITHOUT ROWID;

CREATE INDEX user_ignores_by_target ON user_ignores (target_user_id, user_id);

ALTER TABLE dm_recipients ADD COLUMN request_status TEXT
    CHECK (request_status IS NULL OR request_status IN ('pending', 'ignored'));

ALTER TABLE dm_recipients ADD COLUMN request_messages INTEGER NOT NULL DEFAULT 0
    CHECK (request_messages >= 0);

CREATE INDEX dm_recipients_by_request ON dm_recipients (user_id, dm_id) WHERE request_status IS NOT NULL;

ALTER TABLE user_ui_preferences ADD COLUMN dm_requests INTEGER NOT NULL DEFAULT 1
    CHECK (dm_requests IN (0, 1));

ALTER TABLE user_ui_preferences ADD COLUMN dm_requests_offer INTEGER NOT NULL DEFAULT 0
    CHECK (dm_requests_offer IN (0, 1));

INSERT OR IGNORE INTO user_ui_preferences (user_id, updated_at)
SELECT id, 0 FROM users WHERE is_system = 0 AND is_bot = 0 AND deleted_at IS NULL;

UPDATE user_ui_preferences
SET dm_requests = 0,
    dm_requests_offer = CASE WHEN dm_privacy = 'friends_only' THEN 0 ELSE 1 END;
