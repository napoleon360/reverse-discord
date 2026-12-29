ALTER TABLE reports ADD COLUMN adult_room INTEGER NOT NULL DEFAULT 0 CHECK (adult_room IN (0, 1));

UPDATE reports SET adult_room = 1 WHERE channel_id IN (SELECT id FROM channels WHERE nsfw = 1);
