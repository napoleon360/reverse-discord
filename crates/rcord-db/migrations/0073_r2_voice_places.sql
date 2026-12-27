DROP TABLE voice_departures;

CREATE TABLE voice_places (
    user_id INTEGER PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    session_id INTEGER NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    channel_id INTEGER REFERENCES channels (id) ON DELETE CASCADE,
    dm_id INTEGER REFERENCES dm_channels (id) ON DELETE CASCADE,
    answered INTEGER NOT NULL DEFAULT 0 CHECK (answered IN (0, 1)),
    CHECK ((channel_id IS NULL) <> (dm_id IS NULL))
);
