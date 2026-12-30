ALTER TABLE applications ADD COLUMN oauth_client_secret_hash TEXT;

ALTER TABLE applications ADD COLUMN oauth_redirect_uris_json TEXT NOT NULL DEFAULT '[]';

ALTER TABLE applications ADD COLUMN oauth_public_client INTEGER NOT NULL DEFAULT 0
    CHECK (oauth_public_client IN (0, 1));

ALTER TABLE applications ADD COLUMN oauth_version INTEGER NOT NULL DEFAULT 0;

CREATE TABLE oauth_grants (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    application_id INTEGER NOT NULL REFERENCES applications (id) ON DELETE CASCADE,
    scopes INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    last_used_at INTEGER,
    UNIQUE (user_id, application_id)
);

CREATE INDEX idx_oauth_grants_application ON oauth_grants (application_id);

CREATE TABLE oauth_codes (
    code_hash TEXT PRIMARY KEY NOT NULL,
    grant_id INTEGER NOT NULL REFERENCES oauth_grants (id) ON DELETE CASCADE,
    redirect_uri TEXT NOT NULL,
    code_challenge TEXT,
    scopes INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE INDEX idx_oauth_codes_grant ON oauth_codes (grant_id);

CREATE TABLE oauth_logins (
    family_hash TEXT PRIMARY KEY NOT NULL,
    grant_id INTEGER NOT NULL REFERENCES oauth_grants (id) ON DELETE CASCADE,
    code_hash TEXT NOT NULL UNIQUE,
    access_hash TEXT NOT NULL UNIQUE,
    refresh_hash TEXT NOT NULL,
    scopes INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    renewed_at INTEGER NOT NULL,
    access_expires_at INTEGER NOT NULL,
    refresh_expires_at INTEGER NOT NULL
);

CREATE INDEX idx_oauth_logins_grant ON oauth_logins (grant_id, renewed_at);

CREATE TRIGGER trg_oauth_grants_fall_with_the_password
AFTER UPDATE OF password_hash ON users
WHEN NEW.password_hash IS NOT OLD.password_hash
BEGIN
    DELETE FROM oauth_grants WHERE user_id = NEW.id;
END;

CREATE TRIGGER trg_oauth_grants_fall_with_the_account
AFTER UPDATE OF is_disabled, deleted_at ON users
WHEN NEW.is_disabled = 1 OR NEW.deleted_at IS NOT NULL
BEGIN
    DELETE FROM oauth_grants
    WHERE user_id = NEW.id
       OR application_id IN (
           SELECT id FROM applications WHERE owner_id = NEW.id OR bot_user_id = NEW.id
       );
END;

CREATE TRIGGER trg_oauth_grants_of_a_new_protected_account
AFTER INSERT ON account_safety
WHEN NEW.protected = 1
BEGIN
    UPDATE oauth_grants SET scopes = scopes & ~14 WHERE user_id = NEW.user_id;
END;

CREATE TRIGGER trg_oauth_grants_of_a_protected_account
AFTER UPDATE OF protected ON account_safety
WHEN NEW.protected = 1
BEGIN
    UPDATE oauth_grants SET scopes = scopes & ~14 WHERE user_id = NEW.user_id;
END;
