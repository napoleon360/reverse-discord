CREATE TABLE guild_summary_settings (
    guild_id INTEGER PRIMARY KEY NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    adult_rooms INTEGER NOT NULL DEFAULT 0 CHECK (adult_rooms IN (0, 1)),
    updated_at INTEGER NOT NULL CHECK (updated_at >= 0)
);

DELETE FROM channel_summary_reports WHERE summary_id IN (
    SELECT s.id FROM channel_summaries s JOIN channels c ON c.id = s.channel_id WHERE c.nsfw = 1
);

DELETE FROM channel_summaries WHERE channel_id IN (SELECT id FROM channels WHERE nsfw = 1);

INSERT INTO channel_summary_cursors (channel_id, last_message_id)
SELECT id, 9223372036854775807 FROM channels WHERE nsfw = 1
ON CONFLICT (channel_id) DO UPDATE SET last_message_id = excluded.last_message_id;
