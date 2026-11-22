CREATE TABLE IF NOT EXISTS user_close_friends (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    friend_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, friend_id),
    CHECK (user_id <> friend_id)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_user_close_friends_friend ON user_close_friends (friend_id);

ALTER TABLE user_ui_preferences ADD COLUMN dnd_allow_close_friends INTEGER NOT NULL DEFAULT 1 CHECK (dnd_allow_close_friends IN (0, 1));
