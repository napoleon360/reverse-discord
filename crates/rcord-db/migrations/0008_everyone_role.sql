INSERT INTO roles (id, guild_id, name, permissions, position, color, hoist)
SELECT g.id, g.id, '@everyone', 12315, 0, 0, 0
FROM guilds g
WHERE NOT EXISTS (SELECT 1 FROM roles r WHERE r.id = g.id);

CREATE INDEX IF NOT EXISTS idx_invites_guild ON invites (guild_id);
