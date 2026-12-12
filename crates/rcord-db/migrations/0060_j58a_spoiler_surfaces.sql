ALTER TABLE message_forwards ADD COLUMN spoiler INTEGER NOT NULL DEFAULT 0
    CHECK (spoiler IN (0, 1));

ALTER TABLE reports ADD COLUMN message_spoiler INTEGER NOT NULL DEFAULT 0
    CHECK (message_spoiler IN (0, 1));
