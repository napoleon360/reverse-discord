CREATE TABLE upload_sessions (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    channel_id INTEGER,
    dm_id INTEGER,
    filename TEXT NOT NULL CHECK (length(filename) BETWEEN 1 AND 1024),
    content_type TEXT CHECK (content_type IS NULL OR length(content_type) BETWEEN 3 AND 127),
    total_size INTEGER NOT NULL CHECK (total_size > 0),
    chunk_size INTEGER NOT NULL CHECK (chunk_size > 0),
    chunk_count INTEGER NOT NULL CHECK (chunk_count > 0),
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
    encrypted INTEGER NOT NULL DEFAULT 0 CHECK (encrypted IN (0, 1)),
    spoiler INTEGER NOT NULL DEFAULT 0 CHECK (spoiler IN (0, 1)),
    state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'completing', 'done')),
    attachment_id INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    CHECK ((channel_id IS NULL) <> (dm_id IS NULL)),
    CHECK (state <> 'done' OR attachment_id IS NOT NULL)
);

CREATE INDEX upload_sessions_by_user ON upload_sessions (user_id, state);

CREATE INDEX upload_sessions_by_expiry ON upload_sessions (expires_at);

CREATE TABLE upload_session_chunks (
    session_id INTEGER NOT NULL REFERENCES upload_sessions (id) ON DELETE CASCADE,
    chunk_index INTEGER NOT NULL CHECK (chunk_index >= 0),
    size INTEGER NOT NULL CHECK (size > 0),
    sha256 BLOB NOT NULL CHECK (length(sha256) = 32),
    PRIMARY KEY (session_id, chunk_index)
) WITHOUT ROWID;
