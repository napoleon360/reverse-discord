ALTER TABLE users ADD COLUMN email TEXT CHECK (email IS NULL OR length(email) BETWEEN 3 AND 254);

ALTER TABLE users ADD COLUMN email_verified_at INTEGER;

ALTER TABLE users ADD COLUMN pending_email TEXT CHECK (pending_email IS NULL OR length(pending_email) BETWEEN 3 AND 254);

ALTER TABLE users ADD COLUMN username_changed_at INTEGER;

CREATE UNIQUE INDEX IF NOT EXISTS idx_users_email ON users (email) WHERE email IS NOT NULL;

CREATE TABLE IF NOT EXISTS account_tokens (
    token_hash TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    purpose TEXT NOT NULL CHECK (purpose IN ('email_verify', 'password_reset')),
    email TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_account_tokens_user ON account_tokens (user_id, purpose);

CREATE INDEX IF NOT EXISTS idx_account_tokens_expiry ON account_tokens (expires_at);

CREATE TABLE IF NOT EXISTS user_passkeys (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    credential_id BLOB NOT NULL UNIQUE CHECK (length(credential_id) BETWEEN 1 AND 1023),
    public_key_cbor BLOB NOT NULL,
    algorithm INTEGER NOT NULL CHECK (algorithm IN (-7, -8, -257)),
    sign_count INTEGER NOT NULL DEFAULT 0 CHECK (sign_count >= 0),
    transports TEXT NOT NULL DEFAULT '',
    label TEXT NOT NULL CHECK (length(label) BETWEEN 1 AND 64),
    created_at INTEGER NOT NULL,
    last_used_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_user_passkeys_user ON user_passkeys (user_id);

CREATE TABLE IF NOT EXISTS webauthn_challenges (
    challenge_hash TEXT PRIMARY KEY,
    purpose TEXT NOT NULL CHECK (purpose IN ('register', 'login', 'sudo')),
    user_id INTEGER REFERENCES users(id) ON DELETE CASCADE,
    session_id INTEGER,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_webauthn_challenges_expiry ON webauthn_challenges (expires_at);

CREATE TABLE IF NOT EXISTS qr_logins (
    id INTEGER PRIMARY KEY,
    qr_hash TEXT NOT NULL UNIQUE,
    poll_hash TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending', 'scanned', 'approved', 'cancelled', 'consumed')),
    requester_ip TEXT,
    requester_agent TEXT,
    scanner_id INTEGER REFERENCES users(id) ON DELETE CASCADE,
    session_id INTEGER,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_qr_logins_expiry ON qr_logins (expires_at);
