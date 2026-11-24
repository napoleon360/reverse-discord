ALTER TABLE attachments ADD COLUMN spoiler INTEGER NOT NULL DEFAULT 0 CHECK (spoiler IN (0, 1));

UPDATE attachments SET spoiler = 1 WHERE filename LIKE 'SPOILER~_%' ESCAPE '~';

ALTER TABLE dm_channels ADD COLUMN saved_notes INTEGER NOT NULL DEFAULT 0 CHECK (saved_notes IN (0, 1));

CREATE UNIQUE INDEX IF NOT EXISTS idx_dm_channels_saved_notes ON dm_channels (owner_id) WHERE saved_notes = 1;

ALTER TABLE guild_event_rsvps ADD COLUMN reminded_for INTEGER;

CREATE INDEX IF NOT EXISTS idx_guild_events_scheduled ON guild_events (starts_at) WHERE status = 'scheduled';
