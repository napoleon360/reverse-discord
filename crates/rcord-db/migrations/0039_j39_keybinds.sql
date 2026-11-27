CREATE TABLE user_keybinds (
    user_id INTEGER PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    payload TEXT NOT NULL CHECK (json_valid(payload) AND json_type(payload) = 'array' AND length(payload) <= 16384),
    updated_at INTEGER NOT NULL
);
