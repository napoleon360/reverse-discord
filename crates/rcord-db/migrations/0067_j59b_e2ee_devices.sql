ALTER TABLE user_e2ee_keys ADD COLUMN signing_key_jwk TEXT
    CHECK (signing_key_jwk IS NULL OR (json_valid(signing_key_jwk) AND length(signing_key_jwk) <= 512));

CREATE TABLE e2ee_device_lists (
    user_id INTEGER PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    version INTEGER NOT NULL CHECK (version > 0),
    payload TEXT NOT NULL CHECK (length(payload) BETWEEN 1 AND 8192),
    signature TEXT NOT NULL CHECK (length(signature) = 86),
    updated_at INTEGER NOT NULL
);

CREATE TABLE e2ee_devices (
    user_id INTEGER NOT NULL REFERENCES e2ee_device_lists (user_id) ON DELETE CASCADE,
    device_id TEXT NOT NULL CHECK (length(device_id) = 16),
    public_key_jwk TEXT NOT NULL CHECK (json_valid(public_key_jwk) AND length(public_key_jwk) <= 512),
    added_at INTEGER NOT NULL CHECK (added_at >= 0),
    one_time_high INTEGER NOT NULL DEFAULT 0 CHECK (one_time_high BETWEEN 0 AND 2147483647),
    PRIMARY KEY (user_id, device_id)
);

CREATE TABLE e2ee_signed_prekeys (
    user_id INTEGER NOT NULL,
    device_id TEXT NOT NULL,
    prekey_id INTEGER NOT NULL CHECK (prekey_id BETWEEN 1 AND 2147483647),
    public_key_jwk TEXT NOT NULL CHECK (json_valid(public_key_jwk) AND length(public_key_jwk) <= 512),
    signature TEXT NOT NULL CHECK (length(signature) = 86),
    created_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, device_id),
    FOREIGN KEY (user_id, device_id) REFERENCES e2ee_devices (user_id, device_id) ON DELETE CASCADE
);

CREATE TABLE e2ee_one_time_prekeys (
    user_id INTEGER NOT NULL,
    device_id TEXT NOT NULL,
    prekey_id INTEGER NOT NULL CHECK (prekey_id BETWEEN 1 AND 2147483647),
    public_key_jwk TEXT NOT NULL CHECK (json_valid(public_key_jwk) AND length(public_key_jwk) <= 512),
    PRIMARY KEY (user_id, device_id, prekey_id),
    FOREIGN KEY (user_id, device_id) REFERENCES e2ee_devices (user_id, device_id) ON DELETE CASCADE
);

ALTER TABLE dm_messages ADD COLUMN e2ee_envelope TEXT
    CHECK (e2ee_envelope IS NULL OR (json_valid(e2ee_envelope) AND length(e2ee_envelope) <= 8192));
