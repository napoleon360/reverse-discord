ALTER TABLE user_ui_preferences ADD COLUMN streamer_mode TEXT
    CHECK (streamer_mode IS NULL OR (json_valid(streamer_mode) AND json_type(streamer_mode) = 'object' AND length(streamer_mode) <= 256));
