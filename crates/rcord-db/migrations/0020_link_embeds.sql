CREATE TABLE IF NOT EXISTS link_previews (
    url_hash TEXT PRIMARY KEY NOT NULL,
    url TEXT NOT NULL,
    site_name TEXT,
    author_name TEXT,
    title TEXT,
    description TEXT,
    theme_color TEXT,
    embed_kind TEXT NOT NULL DEFAULT 'link',
    provider TEXT NOT NULL DEFAULT 'generic',
    video_id TEXT,
    thumb_stored_name TEXT,
    thumb_width INTEGER,
    thumb_height INTEGER,
    fetched_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    CHECK (length(url_hash) = 64),
    CHECK (length(url) <= 2000),
    CHECK (embed_kind IN ('link', 'video', 'image')),
    CHECK (provider IN ('youtube', 'generic')),
    CHECK (video_id IS NULL OR length(video_id) = 11),
    CHECK ((thumb_stored_name IS NULL) = (thumb_width IS NULL)),
    CHECK ((thumb_stored_name IS NULL) = (thumb_height IS NULL))
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_link_previews_fetched ON link_previews (fetched_at);

ALTER TABLE messages ADD COLUMN embeds_suppressed INTEGER NOT NULL DEFAULT 0;

ALTER TABLE dm_messages ADD COLUMN embeds_suppressed INTEGER NOT NULL DEFAULT 0;
