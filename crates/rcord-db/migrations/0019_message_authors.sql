CREATE INDEX IF NOT EXISTS idx_messages_author ON messages (author_id, channel_id) WHERE deleted = 0;
