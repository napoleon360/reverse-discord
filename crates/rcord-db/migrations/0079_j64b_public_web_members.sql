DROP VIEW public_web_messages;

DROP VIEW public_web_eligible;

CREATE VIEW public_web_eligible AS
SELECT c.id AS channel_id, c.guild_id AS guild_id
FROM channels c
JOIN roles e ON e.id = c.guild_id AND e.guild_id = c.guild_id AND e.permissions <> 0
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

CREATE VIEW public_web_messages AS
SELECT m.id AS id, m.channel_id AS channel_id, o.guild_id AS guild_id, m.author_id AS author_id,
    m.content AS content, m.edited AS edited, m.reply_to AS reply_to, m.spoiler AS spoiler,
    m.embeds_suppressed AS embeds_suppressed
FROM messages m
JOIN public_web_open o ON o.channel_id = m.channel_id AND m.id > o.opened_id
JOIN guild_members here ON here.guild_id = o.guild_id AND here.user_id = m.author_id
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

DELETE FROM public_web_channels
WHERE NOT EXISTS (
    SELECT 1 FROM public_web_eligible e WHERE e.channel_id = public_web_channels.channel_id
);
