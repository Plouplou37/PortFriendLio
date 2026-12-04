-- Users and their wrapped data keys (ADR-0007).
--
-- Authentication material (passkeys, TOTP secrets, sessions, recovery codes) arrives with
-- the sign-in work (ADR-0006). Row-level security policies arrive in wave 2 (ADR-0020); the
-- owner and circle columns they need are already in place.

CREATE TABLE users (
    id           uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    email        text        NOT NULL,
    display_name text        NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT users_email_shape
        CHECK (char_length(email) BETWEEN 3 AND 254 AND email LIKE '_%@_%'),
    CONSTRAINT users_display_name_length
        CHECK (char_length(display_name) BETWEEN 1 AND 60)
);

-- One account per address, whatever the case it was typed in.
CREATE UNIQUE INDEX users_email_unique ON users (lower(email));

COMMENT ON TABLE users IS
    'People with an account. Personal data: never logged (ADR-0018).';

-- Each user's data encryption key (DEK), wrapped by the master key, which never lives in
-- the database. Deleting a user's rows here is crypto-shredding: every amount sealed with
-- that key becomes unreadable for good, backups included.
CREATE TABLE user_keys (
    user_id            uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    key_version        smallint    NOT NULL CHECK (key_version BETWEEN 1 AND 255),
    master_key_version smallint    NOT NULL CHECK (master_key_version BETWEEN 1 AND 255),
    wrapped_dek        bytea       NOT NULL,
    created_at         timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, key_version),
    -- pfl_crypto format 1: format byte, master key version, 12-byte nonce, 32-byte key,
    -- 16-byte tag. The header must agree with the column used to pick the master key.
    CONSTRAINT user_keys_wrapped_dek_shape CHECK (
        octet_length(wrapped_dek) = 62
        AND get_byte(wrapped_dek, 0) = 1
        AND get_byte(wrapped_dek, 1) = master_key_version
    )
);

COMMENT ON TABLE user_keys IS
    'Per-user data keys wrapped by the master key (ADR-0007). Deleting rows = crypto-shredding.';
