ALTER TABLE guilds ADD COLUMN discover_topic TEXT
    CHECK (discover_topic IS NULL OR discover_topic IN ('gaming', 'music', 'entertainment', 'science_tech', 'education', 'student_hubs'));

ALTER TABLE guilds ADD COLUMN discover_verified INTEGER NOT NULL DEFAULT 0 CHECK (discover_verified IN (0, 1));

UPDATE guilds SET discover_topic = discover_category WHERE discover_category IS NOT NULL;

UPDATE guilds SET discover_category = NULL WHERE discover_category IS NOT NULL;

CREATE TABLE IF NOT EXISTS application_discovery (
    application_id INTEGER PRIMARY KEY NOT NULL REFERENCES applications (id) ON DELETE CASCADE,
    is_discoverable INTEGER NOT NULL DEFAULT 0 CHECK (is_discoverable IN (0, 1)),
    category TEXT CHECK (category IS NULL OR category IN ('games', 'entertainment', 'moderation_tools', 'social', 'services')),
    tags_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(tags_json) AND json_type(tags_json) = 'array'),
    verified INTEGER NOT NULL DEFAULT 0 CHECK (verified IN (0, 1)),
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_application_discovery_listed ON application_discovery (category) WHERE is_discoverable = 1;
