ALTER TABLE channels ADD COLUMN voice_encrypted INTEGER NOT NULL DEFAULT 0
    CHECK (voice_encrypted IN (0, 1));

ALTER TABLE dm_channels ADD COLUMN call_encrypted INTEGER NOT NULL DEFAULT 0
    CHECK (call_encrypted IN (0, 1));
