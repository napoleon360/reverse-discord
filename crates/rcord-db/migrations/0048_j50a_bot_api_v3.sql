ALTER TABLE application_commands ADD COLUMN kind INTEGER NOT NULL DEFAULT 1 CHECK (kind IN (1, 2, 3));

ALTER TABLE application_commands ADD COLUMN default_member_permissions INTEGER CHECK (default_member_permissions IS NULL OR default_member_permissions >= 0);

DROP INDEX IF EXISTS idx_application_commands_scope;

CREATE UNIQUE INDEX IF NOT EXISTS idx_application_commands_scope
    ON application_commands (application_id, IFNULL(guild_id, 0), kind, name);

ALTER TABLE attachments ADD COLUMN description TEXT CHECK (description IS NULL OR length(description) BETWEEN 1 AND 1024);

UPDATE roles SET permissions = permissions | 4194304 WHERE (permissions & 128) <> 0;
