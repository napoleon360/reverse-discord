CREATE TABLE guild_boosts (
    guild_id INTEGER NOT NULL,
    user_id INTEGER NOT NULL,
    slots INTEGER NOT NULL CHECK (slots BETWEEN 1 AND 100),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (guild_id, user_id),
    FOREIGN KEY (guild_id, user_id) REFERENCES guild_members (guild_id, user_id) ON DELETE CASCADE
);

CREATE INDEX idx_guild_boosts_user ON guild_boosts (user_id);

CREATE TABLE guild_boost_rests (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    guild_id INTEGER NOT NULL,
    slots INTEGER NOT NULL CHECK (slots >= 1),
    ready_at INTEGER NOT NULL
);

CREATE INDEX idx_guild_boost_rests_user ON guild_boost_rests (user_id, ready_at);

CREATE TRIGGER trg_guild_boosts_rest_on_delete
AFTER DELETE ON guild_boosts
WHEN OLD.updated_at + 604800 > CAST(strftime('%s', 'now') AS INTEGER)
    AND EXISTS (SELECT 1 FROM users u WHERE u.id = OLD.user_id)
BEGIN
    INSERT INTO guild_boost_rests (user_id, guild_id, slots, ready_at)
    VALUES (OLD.user_id, OLD.guild_id, OLD.slots, OLD.updated_at + 604800);
END;

CREATE TRIGGER trg_guild_boosts_rest_on_fewer
AFTER UPDATE OF slots ON guild_boosts
WHEN NEW.slots < OLD.slots AND OLD.updated_at + 604800 > CAST(strftime('%s', 'now') AS INTEGER)
BEGIN
    INSERT INTO guild_boost_rests (user_id, guild_id, slots, ready_at)
    VALUES (OLD.user_id, OLD.guild_id, OLD.slots - NEW.slots, OLD.updated_at + 604800);
END;

CREATE TRIGGER trg_guild_boosts_leave_with_the_account
AFTER UPDATE OF is_disabled, deleted_at ON users
WHEN NEW.is_disabled = 1 OR NEW.deleted_at IS NOT NULL
BEGIN
    DELETE FROM guild_boosts WHERE user_id = NEW.id;
END;

ALTER TABLE roles ADD COLUMN color_secondary INTEGER
    CHECK (color_secondary IS NULL OR color_secondary BETWEEN 0 AND 16777215);

ALTER TABLE roles ADD COLUMN style TEXT NOT NULL DEFAULT 'solid'
    CHECK (style IN ('solid', 'gradient', 'holographic'));

ALTER TABLE messages ADD COLUMN public_web INTEGER NOT NULL DEFAULT 0 CHECK (public_web IN (0, 1));

CREATE INDEX idx_messages_public_web ON messages (channel_id, id DESC) WHERE public_web = 1;

CREATE TABLE public_web_guilds (
    guild_id INTEGER PRIMARY KEY NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    updated_at INTEGER NOT NULL
);

CREATE TABLE public_web_channels (
    channel_id INTEGER PRIMARY KEY NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    guild_id INTEGER NOT NULL REFERENCES public_web_guilds (guild_id) ON DELETE CASCADE,
    opened_id INTEGER NOT NULL,
    public_since INTEGER NOT NULL
);

CREATE INDEX idx_public_web_channels_guild ON public_web_channels (guild_id);

CREATE TABLE public_web_closed (
    channel_id INTEGER PRIMARY KEY NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    guild_id INTEGER NOT NULL
);

CREATE INDEX idx_public_web_closed_guild ON public_web_closed (guild_id);

CREATE TABLE guild_public_names (
    guild_id INTEGER NOT NULL,
    user_id INTEGER NOT NULL,
    shown_at INTEGER NOT NULL,
    PRIMARY KEY (guild_id, user_id),
    FOREIGN KEY (guild_id, user_id) REFERENCES guild_members (guild_id, user_id) ON DELETE CASCADE
);

CREATE INDEX idx_guild_public_names_user ON guild_public_names (user_id);

CREATE VIEW public_web_eligible AS
SELECT c.id AS channel_id, c.guild_id AS guild_id
FROM channels c
JOIN roles e ON e.id = c.guild_id AND e.guild_id = c.guild_id
LEFT JOIN channel_overwrites own ON own.channel_id = c.id AND own.target_id = c.guild_id
LEFT JOIN channel_overwrites shared ON shared.channel_id = c.parent_id AND shared.target_id = c.guild_id
WHERE c.kind = 'text'
    AND c.nsfw = 0
    AND NOT EXISTS (SELECT 1 FROM forum_channels f WHERE f.channel_id = c.id)
    AND (
        (e.permissions & 2048) <> 0
        OR CASE
            WHEN (COALESCE(own.allow_bits, 0) & 1) = 1 THEN 1
            WHEN (COALESCE(own.deny_bits, 0) & 1) = 1 THEN 0
            WHEN (COALESCE(shared.allow_bits, 0) & 1) = 1 THEN 1
            WHEN (COALESCE(shared.deny_bits, 0) & 1) = 1 THEN 0
            ELSE e.permissions & 1
        END = 1
    );

CREATE VIEW public_web_open AS
SELECT p.channel_id AS channel_id, p.guild_id AS guild_id, p.opened_id AS opened_id, p.public_since AS public_since
FROM public_web_channels p
JOIN public_web_guilds g ON g.guild_id = p.guild_id AND g.enabled = 1
JOIN public_web_eligible e ON e.channel_id = p.channel_id AND e.guild_id = p.guild_id;

CREATE VIEW public_web_messages AS
SELECT m.id AS id, m.channel_id AS channel_id, o.guild_id AS guild_id, m.author_id AS author_id,
    m.content AS content, m.edited AS edited, m.reply_to AS reply_to, m.spoiler AS spoiler,
    m.embeds_suppressed AS embeds_suppressed
FROM messages m
JOIN public_web_open o ON o.channel_id = m.channel_id AND m.id > o.opened_id
JOIN users u ON u.id = m.author_id
WHERE m.public_web = 1
    AND m.deleted = 0
    AND m.expires_at IS NULL
    AND m.thread_id IS NULL
    AND u.is_disabled = 0
    AND u.deleted_at IS NULL
    AND u.is_bot = 0
    AND u.is_system = 0
    AND NOT EXISTS (SELECT 1 FROM guild_bans b WHERE b.guild_id = o.guild_id AND b.user_id = m.author_id)
    AND NOT EXISTS (SELECT 1 FROM automod_alerts a WHERE a.message_id = m.id)
    AND NOT EXISTS (SELECT 1 FROM message_app_data d WHERE d.message_id = m.id)
    AND NOT EXISTS (SELECT 1 FROM message_forwards f WHERE f.message_id = m.id);

CREATE VIEW public_web_names AS
SELECT n.guild_id AS guild_id, n.user_id AS user_id,
    COALESCE(NULLIF(TRIM(m.nickname), ''), NULLIF(TRIM(u.display_name), ''), u.username) AS name
FROM guild_public_names n
JOIN guild_members m ON m.guild_id = n.guild_id AND m.user_id = n.user_id
JOIN users u ON u.id = n.user_id AND u.is_disabled = 0 AND u.deleted_at IS NULL
WHERE NOT EXISTS (SELECT 1 FROM account_safety s WHERE s.user_id = n.user_id AND s.protected = 1);

CREATE TRIGGER trg_public_web_closed
AFTER DELETE ON public_web_channels
WHEN EXISTS (SELECT 1 FROM channels c WHERE c.id = OLD.channel_id)
BEGIN
    INSERT OR IGNORE INTO public_web_closed (channel_id, guild_id) VALUES (OLD.channel_id, OLD.guild_id);
END;

CREATE TRIGGER trg_public_web_guild_off
AFTER UPDATE OF enabled ON public_web_guilds
WHEN NEW.enabled = 0
BEGIN
    DELETE FROM public_web_channels WHERE guild_id = NEW.guild_id;
END;

CREATE TRIGGER trg_public_web_role
AFTER UPDATE OF permissions ON roles
WHEN NEW.id = NEW.guild_id AND EXISTS (SELECT 1 FROM public_web_channels p WHERE p.guild_id = NEW.guild_id)
BEGIN
    DELETE FROM public_web_channels
    WHERE guild_id = NEW.guild_id AND NOT EXISTS (
        SELECT 1 FROM public_web_eligible e WHERE e.channel_id = public_web_channels.channel_id
    );
END;

CREATE TRIGGER trg_public_web_overwrite_added
AFTER INSERT ON channel_overwrites
WHEN EXISTS (SELECT 1 FROM public_web_channels p WHERE p.guild_id = NEW.target_id)
BEGIN
    DELETE FROM public_web_channels
    WHERE guild_id = NEW.target_id AND NOT EXISTS (
        SELECT 1 FROM public_web_eligible e WHERE e.channel_id = public_web_channels.channel_id
    );
END;

CREATE TRIGGER trg_public_web_overwrite_changed
AFTER UPDATE ON channel_overwrites
WHEN EXISTS (SELECT 1 FROM public_web_channels p WHERE p.guild_id = NEW.target_id)
BEGIN
    DELETE FROM public_web_channels
    WHERE guild_id = NEW.target_id AND NOT EXISTS (
        SELECT 1 FROM public_web_eligible e WHERE e.channel_id = public_web_channels.channel_id
    );
END;

CREATE TRIGGER trg_public_web_overwrite_removed
AFTER DELETE ON channel_overwrites
WHEN EXISTS (SELECT 1 FROM public_web_channels p WHERE p.guild_id = OLD.target_id)
BEGIN
    DELETE FROM public_web_channels
    WHERE guild_id = OLD.target_id AND NOT EXISTS (
        SELECT 1 FROM public_web_eligible e WHERE e.channel_id = public_web_channels.channel_id
    );
END;

CREATE TRIGGER trg_public_web_channel
AFTER UPDATE OF nsfw, kind, parent_id ON channels
WHEN EXISTS (SELECT 1 FROM public_web_channels p WHERE p.channel_id = NEW.id)
BEGIN
    DELETE FROM public_web_channels
    WHERE channel_id = NEW.id AND NOT EXISTS (
        SELECT 1 FROM public_web_eligible e WHERE e.channel_id = public_web_channels.channel_id
    );
END;

CREATE TRIGGER trg_public_web_name_added_protection
AFTER INSERT ON account_safety
WHEN NEW.protected = 1
BEGIN
    DELETE FROM guild_public_names WHERE user_id = NEW.user_id;
END;

CREATE TRIGGER trg_public_web_name_protected
AFTER UPDATE OF protected ON account_safety
WHEN NEW.protected = 1
BEGIN
    DELETE FROM guild_public_names WHERE user_id = NEW.user_id;
END;
