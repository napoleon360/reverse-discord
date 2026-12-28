CREATE TABLE guild_admission (
    guild_id INTEGER PRIMARY KEY NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    applications INTEGER NOT NULL DEFAULT 0 CHECK (applications IN (0, 1)),
    questions_json TEXT NOT NULL DEFAULT '[]'
        CHECK (json_valid(questions_json) AND json_type(questions_json) = 'array' AND json_array_length(questions_json) <= 5),
    updated_at INTEGER NOT NULL
);

CREATE TABLE guild_applications (
    id INTEGER PRIMARY KEY NOT NULL,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    status TEXT NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'approved', 'rejected', 'withdrawn', 'expired')),
    source TEXT NOT NULL CHECK (source IN ('invite', 'vanity', 'discovery')),
    answers_json TEXT NOT NULL DEFAULT '[]'
        CHECK (json_valid(answers_json) AND json_type(answers_json) = 'array'),
    reviewer_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    note TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 300),
    contacted_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    contacted_at INTEGER,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    decided_at INTEGER,
    joined_at INTEGER,
    CHECK ((status = 'pending') = (decided_at IS NULL)),
    CHECK (joined_at IS NULL OR status = 'approved')
);

CREATE UNIQUE INDEX idx_guild_applications_pending ON guild_applications (guild_id, user_id) WHERE status = 'pending';

CREATE INDEX idx_guild_applications_guild ON guild_applications (guild_id, status, id);

CREATE INDEX idx_guild_applications_user ON guild_applications (user_id, guild_id);

CREATE INDEX idx_guild_applications_reviewer ON guild_applications (reviewer_id) WHERE reviewer_id IS NOT NULL;

CREATE INDEX idx_guild_applications_contact ON guild_applications (contacted_by) WHERE contacted_by IS NOT NULL;

CREATE TRIGGER trg_guild_admission_on_join
BEFORE INSERT ON guild_members
WHEN EXISTS (SELECT 1 FROM guild_admission a WHERE a.guild_id = NEW.guild_id AND a.applications = 1)
    AND NOT EXISTS (SELECT 1 FROM guilds g WHERE g.id = NEW.guild_id AND g.owner_id = NEW.user_id)
    AND NOT EXISTS (SELECT 1 FROM users u WHERE u.id = NEW.user_id AND (u.is_bot = 1 OR u.is_system = 1))
    AND NOT EXISTS (SELECT 1 FROM guild_members m WHERE m.guild_id = NEW.guild_id AND m.user_id = NEW.user_id)
    AND NOT EXISTS (
        SELECT 1 FROM guild_applications p
        WHERE p.guild_id = NEW.guild_id AND p.user_id = NEW.user_id AND p.status = 'approved' AND p.joined_at IS NULL
    )
BEGIN
    SELECT RAISE(ABORT, 'application_required');
END;

CREATE TRIGGER trg_guild_applications_on_join
AFTER INSERT ON guild_members
BEGIN
    UPDATE guild_applications SET joined_at = CAST(strftime('%s', 'now') AS INTEGER)
    WHERE guild_id = NEW.guild_id AND user_id = NEW.user_id AND status = 'approved' AND joined_at IS NULL;
    UPDATE guild_applications
    SET status = 'withdrawn', answers_json = '[]', decided_at = CAST(strftime('%s', 'now') AS INTEGER)
    WHERE guild_id = NEW.guild_id AND user_id = NEW.user_id AND status = 'pending';
END;

CREATE TRIGGER trg_guild_applications_on_ban
AFTER INSERT ON guild_bans
BEGIN
    UPDATE guild_applications
    SET status = 'rejected', reviewer_id = NEW.moderator_id, decided_at = CAST(strftime('%s', 'now') AS INTEGER)
    WHERE guild_id = NEW.guild_id AND user_id = NEW.user_id AND status = 'pending';
END;

CREATE TABLE guild_vanities (
    slug TEXT PRIMARY KEY NOT NULL
        CHECK (length(slug) BETWEEN 3 AND 32 AND slug NOT GLOB '*[^a-z0-9-]*'),
    guild_id INTEGER REFERENCES guilds (id) ON DELETE SET NULL,
    active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
    uses INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    held_until INTEGER,
    CHECK ((active = 1) = (held_until IS NULL)),
    CHECK (active = 0 OR guild_id IS NOT NULL)
);

CREATE UNIQUE INDEX idx_guild_vanities_active ON guild_vanities (guild_id) WHERE active = 1;

CREATE INDEX idx_guild_vanities_guild ON guild_vanities (guild_id) WHERE guild_id IS NOT NULL;

CREATE TRIGGER trg_guild_vanities_on_delete
BEFORE DELETE ON guilds
BEGIN
    UPDATE guild_vanities
    SET active = 0, held_until = CAST(strftime('%s', 'now') AS INTEGER) + 2592000
    WHERE guild_id = OLD.id AND active = 1;
END;

CREATE TRIGGER trg_invites_never_meet_a_vanity
BEFORE INSERT ON invites
WHEN EXISTS (SELECT 1 FROM guild_vanities v WHERE v.slug = lower(NEW.code))
BEGIN
    SELECT RAISE(ABORT, 'code_is_a_vanity');
END;

CREATE TABLE guild_guides (
    guild_id INTEGER PRIMARY KEY NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    welcome TEXT NOT NULL DEFAULT '' CHECK (length(welcome) <= 1000),
    author_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    tasks_json TEXT NOT NULL DEFAULT '[]'
        CHECK (json_valid(tasks_json) AND json_type(tasks_json) = 'array' AND json_array_length(tasks_json) <= 5),
    resources_json TEXT NOT NULL DEFAULT '[]'
        CHECK (json_valid(resources_json) AND json_type(resources_json) = 'array' AND json_array_length(resources_json) <= 7),
    updated_at INTEGER NOT NULL
);

CREATE INDEX idx_guild_guides_author ON guild_guides (author_id) WHERE author_id IS NOT NULL;

CREATE TABLE guild_guide_progress (
    guild_id INTEGER NOT NULL,
    user_id INTEGER NOT NULL,
    task_id TEXT NOT NULL CHECK (length(task_id) BETWEEN 1 AND 16),
    done_at INTEGER NOT NULL,
    PRIMARY KEY (guild_id, user_id, task_id),
    FOREIGN KEY (guild_id, user_id) REFERENCES guild_members (guild_id, user_id) ON DELETE CASCADE
);

CREATE TABLE guild_guide_hidden (
    guild_id INTEGER NOT NULL,
    user_id INTEGER NOT NULL,
    hidden_at INTEGER NOT NULL,
    PRIMARY KEY (guild_id, user_id),
    FOREIGN KEY (guild_id, user_id) REFERENCES guild_members (guild_id, user_id) ON DELETE CASCADE
);
