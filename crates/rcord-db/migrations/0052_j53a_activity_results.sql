CREATE TABLE IF NOT EXISTS activity_results (
    id INTEGER PRIMARY KEY,
    session_id INTEGER NOT NULL,
    activity_id TEXT NOT NULL CHECK (activity_id LIKE 'rcord:%' AND length(activity_id) <= 64),
    channel_id INTEGER NOT NULL,
    guild_id INTEGER,
    summary TEXT NOT NULL CHECK (json_valid(summary) AND json_type(summary) = 'object' AND length(summary) <= 49152),
    created_at INTEGER NOT NULL CHECK (created_at >= 0)
);

CREATE INDEX IF NOT EXISTS idx_activity_results_channel ON activity_results (channel_id, created_at);
