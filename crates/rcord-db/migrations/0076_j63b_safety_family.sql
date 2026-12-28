ALTER TABLE channels ADD COLUMN nsfw INTEGER NOT NULL DEFAULT 0
    CHECK (nsfw IN (0, 1));

ALTER TABLE attachments ADD COLUMN sensitive INTEGER NOT NULL DEFAULT 0
    CHECK (sensitive IN (0, 1));

CREATE TABLE account_safety (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    protected INTEGER NOT NULL DEFAULT 0 CHECK (protected IN (0, 1)),
    age_confirmed_at INTEGER,
    sensitive_media TEXT NOT NULL DEFAULT 'flagged'
        CHECK (sensitive_media IN ('show', 'flagged', 'strangers', 'all')),
    CHECK (protected = 0 OR age_confirmed_at IS NULL)
);

CREATE TABLE family_codes (
    youth_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    code_hash TEXT NOT NULL UNIQUE,
    expires_at INTEGER NOT NULL
);

CREATE TABLE family_links (
    id INTEGER PRIMARY KEY,
    parent_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    youth_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    accepted_at INTEGER,
    locked INTEGER NOT NULL DEFAULT 0 CHECK (locked IN (0, 1)),
    UNIQUE (parent_id, youth_id),
    CHECK (parent_id <> youth_id),
    CHECK (locked = 0 OR accepted_at IS NOT NULL)
);

CREATE INDEX idx_family_links_youth ON family_links (youth_id);

CREATE TABLE family_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    link_id INTEGER NOT NULL REFERENCES family_links(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('friend', 'guild', 'voice_call', 'video_call', 'setting')),
    subject_id INTEGER,
    setting TEXT CHECK (setting IN ('password', 'two_factor', 'email', 'passkeys', 'protection', 'privacy')),
    happened_at INTEGER NOT NULL,
    CHECK ((kind IN ('friend', 'guild')) = (subject_id IS NOT NULL)),
    CHECK ((kind = 'setting') = (setting IS NOT NULL))
);

CREATE INDEX idx_family_events_link ON family_events (link_id, happened_at);
