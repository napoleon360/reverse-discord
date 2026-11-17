CREATE VIRTUAL TABLE IF NOT EXISTS dm_messages_fts USING fts5(content, dm_id);

INSERT INTO dm_messages_fts (rowid, content, dm_id)
SELECT id, content, dm_id FROM dm_messages WHERE deleted = 0;

CREATE TRIGGER IF NOT EXISTS dm_messages_fts_after_insert AFTER INSERT ON dm_messages
WHEN new.deleted = 0
BEGIN
    INSERT INTO dm_messages_fts (rowid, content, dm_id)
    VALUES (new.id, new.content, new.dm_id);
END;

CREATE TRIGGER IF NOT EXISTS dm_messages_fts_after_update AFTER UPDATE OF content, deleted, dm_id ON dm_messages
BEGIN
    DELETE FROM dm_messages_fts WHERE rowid = old.id;
    INSERT INTO dm_messages_fts (rowid, content, dm_id)
    SELECT new.id, new.content, new.dm_id WHERE new.deleted = 0;
END;

CREATE TRIGGER IF NOT EXISTS dm_messages_fts_after_delete AFTER DELETE ON dm_messages
BEGIN
    DELETE FROM dm_messages_fts WHERE rowid = old.id;
END;

CREATE TABLE IF NOT EXISTS polls (
    id INTEGER PRIMARY KEY NOT NULL,
    message_id INTEGER UNIQUE REFERENCES messages (id) ON DELETE CASCADE,
    dm_message_id INTEGER UNIQUE REFERENCES dm_messages (id) ON DELETE CASCADE,
    question TEXT NOT NULL CHECK (length(question) BETWEEN 1 AND 300),
    answers TEXT NOT NULL CHECK (json_valid(answers) AND json_array_length(answers) BETWEEN 2 AND 10),
    allow_multiselect INTEGER NOT NULL DEFAULT 0 CHECK (allow_multiselect IN (0, 1)),
    CHECK ((message_id IS NULL) <> (dm_message_id IS NULL)),
    CHECK (id = COALESCE(message_id, dm_message_id))
);

CREATE TABLE IF NOT EXISTS poll_votes (
    poll_id INTEGER NOT NULL REFERENCES polls (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    answer_id INTEGER NOT NULL CHECK (answer_id BETWEEN 1 AND 10),
    PRIMARY KEY (poll_id, user_id, answer_id)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_poll_votes_user ON poll_votes (user_id);

CREATE TABLE IF NOT EXISTS bookmarks (
    id INTEGER PRIMARY KEY NOT NULL,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    message_id INTEGER REFERENCES messages (id) ON DELETE CASCADE,
    dm_message_id INTEGER REFERENCES dm_messages (id) ON DELETE CASCADE,
    attachment_id INTEGER REFERENCES attachments (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    CHECK ((message_id IS NULL) <> (dm_message_id IS NULL))
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_bookmarks_target
    ON bookmarks (user_id, COALESCE(message_id, dm_message_id), COALESCE(attachment_id, 0));
CREATE INDEX IF NOT EXISTS idx_bookmarks_user ON bookmarks (user_id, id DESC);
CREATE INDEX IF NOT EXISTS idx_bookmarks_message ON bookmarks (message_id);
CREATE INDEX IF NOT EXISTS idx_bookmarks_dm_message ON bookmarks (dm_message_id);
CREATE INDEX IF NOT EXISTS idx_bookmarks_attachment ON bookmarks (attachment_id);
