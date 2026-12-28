CREATE TABLE guild_insights (
    guild_id INTEGER PRIMARY KEY NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    keep_days INTEGER NOT NULL DEFAULT 180 CHECK (keep_days BETWEEN 30 AND 730),
    started_at INTEGER,
    updated_at INTEGER NOT NULL,
    CHECK ((enabled = 1) = (started_at IS NOT NULL))
);

CREATE TABLE guild_daily_stats (
    guild_id INTEGER NOT NULL REFERENCES guild_insights (guild_id) ON DELETE CASCADE,
    day INTEGER NOT NULL,
    members INTEGER NOT NULL DEFAULT 0,
    arrivals INTEGER NOT NULL DEFAULT 0,
    departures INTEGER NOT NULL DEFAULT 0,
    messages INTEGER NOT NULL DEFAULT 0,
    active_authors INTEGER NOT NULL DEFAULT 0,
    voice_secs INTEGER NOT NULL DEFAULT 0,
    voice_users INTEGER NOT NULL DEFAULT 0,
    kept_d1 INTEGER,
    kept_d7 INTEGER,
    PRIMARY KEY (guild_id, day)
) WITHOUT ROWID;

CREATE TABLE guild_channel_daily_stats (
    guild_id INTEGER NOT NULL REFERENCES guild_insights (guild_id) ON DELETE CASCADE,
    day INTEGER NOT NULL,
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    messages INTEGER NOT NULL DEFAULT 0,
    voice_secs INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (guild_id, day, channel_id)
) WITHOUT ROWID;

CREATE INDEX idx_guild_channel_daily_stats_channel ON guild_channel_daily_stats (channel_id);

CREATE TABLE guild_hourly_activity (
    guild_id INTEGER NOT NULL REFERENCES guild_insights (guild_id) ON DELETE CASCADE,
    day INTEGER NOT NULL,
    hour INTEGER NOT NULL CHECK (hour BETWEEN 0 AND 23),
    messages INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (guild_id, day, hour)
) WITHOUT ROWID;

CREATE TABLE guild_invite_stats (
    guild_id INTEGER NOT NULL REFERENCES guild_insights (guild_id) ON DELETE CASCADE,
    day INTEGER NOT NULL,
    vanity INTEGER NOT NULL CHECK (vanity IN (0, 1)),
    code TEXT NOT NULL,
    arrivals INTEGER NOT NULL DEFAULT 0,
    kept_d7 INTEGER,
    PRIMARY KEY (guild_id, day, vanity, code)
) WITHOUT ROWID;

CREATE TABLE guild_invite_waits (
    guild_id INTEGER NOT NULL,
    user_id INTEGER NOT NULL,
    day INTEGER NOT NULL,
    vanity INTEGER NOT NULL CHECK (vanity IN (0, 1)),
    code TEXT NOT NULL,
    PRIMARY KEY (guild_id, user_id),
    FOREIGN KEY (guild_id, user_id) REFERENCES guild_members (guild_id, user_id) ON DELETE CASCADE
) WITHOUT ROWID;

CREATE INDEX idx_guild_invite_waits_user ON guild_invite_waits (user_id);

ALTER TABLE guild_applications ADD COLUMN invite_code TEXT;

CREATE TRIGGER trg_guild_applications_forget_code
AFTER UPDATE OF status ON guild_applications
WHEN NEW.status <> 'pending' AND NEW.invite_code IS NOT NULL
BEGIN
    UPDATE guild_applications SET invite_code = NULL WHERE id = NEW.id;
END;

CREATE TRIGGER trg_insights_on_join
AFTER INSERT ON guild_members
WHEN EXISTS (SELECT 1 FROM guild_insights i WHERE i.guild_id = NEW.guild_id AND i.enabled = 1)
    AND EXISTS (SELECT 1 FROM users u WHERE u.id = NEW.user_id AND u.is_bot = 0 AND u.is_system = 0)
BEGIN
    INSERT INTO guild_daily_stats (guild_id, day, members)
    SELECT NEW.guild_id, CAST(COALESCE(strftime('%s', NEW.joined_at), strftime('%s', 'now')) AS INTEGER) / 86400,
        (SELECT COUNT(*) - 1 FROM guild_members m
         JOIN users u ON u.id = m.user_id AND u.is_bot = 0 AND u.is_system = 0
         WHERE m.guild_id = NEW.guild_id)
    WHERE NOT EXISTS (
        SELECT 1 FROM guild_daily_stats s
        WHERE s.guild_id = NEW.guild_id
            AND s.day = CAST(COALESCE(strftime('%s', NEW.joined_at), strftime('%s', 'now')) AS INTEGER) / 86400
    );
    UPDATE guild_daily_stats SET members = members + 1, arrivals = arrivals + 1
    WHERE guild_id = NEW.guild_id
        AND day = CAST(COALESCE(strftime('%s', NEW.joined_at), strftime('%s', 'now')) AS INTEGER) / 86400;
END;

CREATE TRIGGER trg_insights_on_leave
AFTER DELETE ON guild_members
WHEN EXISTS (SELECT 1 FROM guild_insights i WHERE i.guild_id = OLD.guild_id AND i.enabled = 1)
    AND EXISTS (SELECT 1 FROM guilds g WHERE g.id = OLD.guild_id)
    AND EXISTS (SELECT 1 FROM users u WHERE u.id = OLD.user_id AND u.is_bot = 0 AND u.is_system = 0)
BEGIN
    INSERT INTO guild_daily_stats (guild_id, day, members)
    SELECT OLD.guild_id, CAST(strftime('%s', 'now') AS INTEGER) / 86400,
        (SELECT COUNT(*) + 1 FROM guild_members m
         JOIN users u ON u.id = m.user_id AND u.is_bot = 0 AND u.is_system = 0
         WHERE m.guild_id = OLD.guild_id)
    WHERE NOT EXISTS (
        SELECT 1 FROM guild_daily_stats s
        WHERE s.guild_id = OLD.guild_id AND s.day = CAST(strftime('%s', 'now') AS INTEGER) / 86400
    );
    UPDATE guild_daily_stats SET members = MAX(members - 1, 0), departures = departures + 1
    WHERE guild_id = OLD.guild_id AND day = CAST(strftime('%s', 'now') AS INTEGER) / 86400;
END;
