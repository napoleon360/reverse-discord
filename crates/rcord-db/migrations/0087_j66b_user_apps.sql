ALTER TABLE applications ADD COLUMN integration_types INTEGER NOT NULL DEFAULT 1
    CHECK (integration_types BETWEEN 1 AND 3);

ALTER TABLE application_commands ADD COLUMN integration_types INTEGER
    CHECK (integration_types IS NULL OR integration_types BETWEEN 1 AND 3);

ALTER TABLE application_commands ADD COLUMN reach INTEGER NOT NULL DEFAULT 1
    CHECK (reach BETWEEN 1 AND 7);

UPDATE application_commands SET reach = contexts;

ALTER TABLE application_commands DROP COLUMN contexts;

ALTER TABLE application_commands RENAME COLUMN reach TO contexts;

ALTER TABLE message_app_data ADD COLUMN personal_user_id INTEGER;

ALTER TABLE dm_message_app_data ADD COLUMN personal_user_id INTEGER;

CREATE INDEX idx_message_app_data_personal
    ON message_app_data (personal_user_id) WHERE personal_user_id IS NOT NULL;

CREATE INDEX idx_dm_message_app_data_personal
    ON dm_message_app_data (personal_user_id) WHERE personal_user_id IS NOT NULL;

CREATE TABLE user_application_installs (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    application_id INTEGER NOT NULL REFERENCES applications (id) ON DELETE CASCADE,
    installed_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, application_id)
) WITHOUT ROWID;

CREATE INDEX idx_user_application_installs_application
    ON user_application_installs (application_id);

CREATE TRIGGER trg_user_apps_fall_with_the_account
AFTER UPDATE OF is_disabled, deleted_at ON users
WHEN NEW.is_disabled = 1 OR NEW.deleted_at IS NOT NULL
BEGIN
    DELETE FROM user_application_installs
    WHERE (NEW.deleted_at IS NOT NULL AND user_id = NEW.id)
       OR application_id IN (
           SELECT id FROM applications WHERE owner_id = NEW.id OR bot_user_id = NEW.id
       );
END;

CREATE TRIGGER trg_user_apps_fall_when_no_longer_offered
AFTER UPDATE OF integration_types ON applications
WHEN (NEW.integration_types & 2) = 0
BEGIN
    DELETE FROM user_application_installs WHERE application_id = NEW.id;
END;

CREATE TRIGGER trg_user_apps_of_a_new_protected_account
AFTER INSERT ON account_safety
WHEN NEW.protected = 1
BEGIN
    DELETE FROM user_application_installs WHERE user_id = NEW.user_id;
END;

CREATE TRIGGER trg_user_apps_of_a_protected_account
AFTER UPDATE OF protected ON account_safety
WHEN NEW.protected = 1 AND OLD.protected = 0
BEGIN
    DELETE FROM user_application_installs WHERE user_id = NEW.user_id;
END;

UPDATE roles SET permissions = permissions | 16777216
WHERE id = guild_id AND (permissions & 2) <> 0;

INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
SELECT DISTINCT c.id, c.guild_id, 'role', 0, 16777216
FROM channel_overwrites o
JOIN channels c ON c.id = o.channel_id
WHERE (o.deny_bits & 3) <> 0
  AND o.target_id <> c.guild_id
  AND (
      (o.target_kind = 'member'
       AND EXISTS (SELECT 1 FROM users u WHERE u.id = o.target_id AND u.is_bot = 1))
      OR (o.target_kind = 'role'
          AND (EXISTS (SELECT 1 FROM application_installs i WHERE i.role_id = o.target_id)
               OR EXISTS (SELECT 1 FROM member_roles r JOIN users u ON u.id = r.user_id
                          WHERE r.role_id = o.target_id AND u.is_bot = 1)))
  )
ON CONFLICT (channel_id, target_id) DO UPDATE SET deny_bits = deny_bits | 16777216;
