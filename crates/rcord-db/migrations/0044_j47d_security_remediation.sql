CREATE TABLE guild_member_sanctions (
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    communication_disabled_until INTEGER,
    server_mute INTEGER NOT NULL DEFAULT 0 CHECK (server_mute IN (0, 1)),
    server_deaf INTEGER NOT NULL DEFAULT 0 CHECK (server_deaf IN (0, 1)),
    PRIMARY KEY (guild_id, user_id)
);

INSERT INTO guild_member_sanctions (guild_id, user_id, communication_disabled_until, server_mute, server_deaf)
SELECT guild_id, user_id,
       CASE WHEN communication_disabled_until > CAST(strftime('%s', 'now') AS INTEGER)
            THEN communication_disabled_until END,
       CASE WHEN server_mute <> 0 THEN 1 ELSE 0 END,
       CASE WHEN server_deaf <> 0 THEN 1 ELSE 0 END
FROM guild_members
WHERE communication_disabled_until > CAST(strftime('%s', 'now') AS INTEGER)
   OR server_mute <> 0
   OR server_deaf <> 0;

ALTER TABLE guild_members DROP COLUMN communication_disabled_until;
ALTER TABLE guild_members DROP COLUMN server_mute;
ALTER TABLE guild_members DROP COLUMN server_deaf;

ALTER TABLE users ADD COLUMN username_canonical TEXT;

CREATE UNIQUE INDEX idx_users_username_canonical
    ON users (username_canonical)
    WHERE username_canonical IS NOT NULL;
