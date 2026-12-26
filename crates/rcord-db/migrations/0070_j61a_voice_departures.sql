CREATE TABLE voice_departures (
    user_id INTEGER PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    left_at INTEGER NOT NULL CHECK (left_at >= 0)
);
