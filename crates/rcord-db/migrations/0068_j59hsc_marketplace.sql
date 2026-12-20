CREATE TABLE marketplace_mods (
    id INTEGER PRIMARY KEY NOT NULL,
    slug TEXT NOT NULL UNIQUE CHECK (length(slug) BETWEEN 1 AND 64),
    manifest_id TEXT NOT NULL UNIQUE CHECK (length(manifest_id) BETWEEN 1 AND 64),
    author_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 256),
    summary TEXT NOT NULL CHECK (length(summary) <= 560),
    description TEXT NOT NULL CHECK (length(description) <= 1120),
    class TEXT NOT NULL CHECK (class IN ('theme', 'soundpack', 'plugin')),
    latest_version_id INTEGER,
    latest_version TEXT,
    status TEXT NOT NULL DEFAULT 'pending_review'
        CHECK (status IN ('pending_review', 'approved', 'rejected', 'revoked')),
    verified INTEGER NOT NULL DEFAULT 0 CHECK (verified IN (0, 1)),
    featured INTEGER NOT NULL DEFAULT 0 CHECK (featured IN (0, 1)),
    installs INTEGER NOT NULL DEFAULT 0 CHECK (installs >= 0),
    rating_average REAL NOT NULL DEFAULT 0 CHECK (rating_average BETWEEN 0 AND 5),
    rating_count INTEGER NOT NULL DEFAULT 0 CHECK (rating_count >= 0),
    revoked_reason TEXT CHECK (revoked_reason IS NULL OR length(revoked_reason) <= 2000),
    revoked_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX marketplace_mods_by_author ON marketplace_mods (author_id, created_at);
CREATE INDEX marketplace_mods_by_status ON marketplace_mods (status, updated_at);

CREATE TABLE marketplace_mod_versions (
    id INTEGER PRIMARY KEY NOT NULL,
    mod_id INTEGER NOT NULL REFERENCES marketplace_mods (id) ON DELETE CASCADE,
    version TEXT NOT NULL CHECK (length(version) BETWEEN 1 AND 32),
    manifest TEXT NOT NULL CHECK (json_valid(manifest) AND length(manifest) <= 65536),
    permissions TEXT NOT NULL CHECK (json_valid(permissions) AND length(permissions) <= 4096),
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
    size INTEGER NOT NULL CHECK (size > 0),
    storage_path TEXT NOT NULL CHECK (length(storage_path) BETWEEN 1 AND 128),
    release_notes TEXT NOT NULL CHECK (length(release_notes) <= 4000),
    summary TEXT NOT NULL DEFAULT '' CHECK (length(summary) <= 560),
    sounds TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(sounds) AND length(sounds) <= 32768),
    status TEXT NOT NULL DEFAULT 'pending_review'
        CHECK (status IN ('pending_review', 'approved', 'rejected', 'revoked')),
    reviewer_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    review_reason TEXT CHECK (review_reason IS NULL OR length(review_reason) <= 2000),
    reviewed_at INTEGER,
    created_at INTEGER NOT NULL,
    UNIQUE (mod_id, version)
);

CREATE INDEX marketplace_versions_by_status ON marketplace_mod_versions (status, created_at);

CREATE TABLE marketplace_mod_ratings (
    mod_id INTEGER NOT NULL REFERENCES marketplace_mods (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    stars INTEGER NOT NULL CHECK (stars BETWEEN 1 AND 5),
    review TEXT NOT NULL CHECK (length(review) <= 2000),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (mod_id, user_id)
);

CREATE INDEX marketplace_ratings_by_user ON marketplace_mod_ratings (user_id);

CREATE TABLE marketplace_mod_reports (
    id INTEGER PRIMARY KEY NOT NULL,
    mod_id INTEGER NOT NULL REFERENCES marketplace_mods (id) ON DELETE CASCADE,
    reporter_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    reason TEXT NOT NULL CHECK (length(reason) BETWEEN 1 AND 2000),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'resolved', 'dismissed')),
    resolver_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    resolved_at INTEGER,
    created_at INTEGER NOT NULL,
    UNIQUE (mod_id, reporter_id)
);

CREATE INDEX marketplace_reports_by_status ON marketplace_mod_reports (status, created_at);

CREATE TABLE marketplace_mod_installs (
    mod_id INTEGER NOT NULL REFERENCES marketplace_mods (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    version_id INTEGER NOT NULL,
    installed_at INTEGER NOT NULL,
    PRIMARY KEY (mod_id, user_id)
);

CREATE INDEX marketplace_installs_by_user ON marketplace_mod_installs (user_id, installed_at);
