-- Accounts, sessions and sign-in factors (ADR-0006, ADR-0023, ADR-0024).
--
-- Secrets are never stored as given: session, magic-link and enrollment tokens are kept
-- as SHA-256 hashes (256-bit random tokens need no slow hash), recovery codes as Argon2id
-- hashes, the TOTP secret sealed with the user's data key (ADR-0007). Passkeys hold
-- public keys only.
--
-- Lifetimes are enforced here as well as in the code, so a bug cannot mint a token that
-- outlives the policy.

-- The language of a user's emails and of the app when they sign in.
ALTER TABLE users
    ADD COLUMN locale text NOT NULL DEFAULT 'fr' CHECK (locale IN ('fr', 'en'));

-- ── Sessions ─────────────────────────────────────────────────────────────────

-- One row per signed-in browser. The cookie `__Host-pfl_session` holds a 256-bit random
-- token; only its SHA-256 is stored, so a leaked dump holds no usable session.
--
-- A session never changes stage: every step up (second factor accepted, enrollment
-- finished) issues a new session with a new token and deletes the old one, so a token
-- seen before sign-in is never worth anything after it (session fixation).
CREATE TABLE sessions (
    id               uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id          uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    token_hash       bytea       NOT NULL CHECK (octet_length(token_hash) = 32),
    -- second_factor: the magic link was used, a TOTP or recovery code must follow.
    -- enrollment:    a new account registers its first factors.
    -- active:        fully signed in.
    stage            text        NOT NULL CHECK (stage IN ('second_factor', 'enrollment', 'active')),
    created_at       timestamptz NOT NULL DEFAULT now(),
    -- Refreshed at most once a minute; seven days without use ends the session.
    last_seen_at     timestamptz NOT NULL DEFAULT now(),
    expires_at       timestamptz NOT NULL,
    -- Last time the user proved a full second factor (sign-in or step-up). Sensitive
    -- actions require it to be recent (ADR-0024).
    authenticated_at timestamptz,
    -- Shown in the user's list of sessions ("Firefox on Android"). Truncated by the api.
    user_agent       text        CHECK (char_length(user_agent) <= 256),
    CONSTRAINT sessions_token_hash_unique UNIQUE (token_hash),
    CONSTRAINT sessions_absolute_lifetime
        CHECK (expires_at > created_at AND expires_at <= created_at + interval '30 days'),
    CONSTRAINT sessions_pending_lifetime
        CHECK (stage = 'active' OR expires_at <= created_at + interval '30 minutes'),
    CONSTRAINT sessions_active_is_authenticated
        CHECK (stage <> 'active' OR authenticated_at IS NOT NULL),
    CONSTRAINT sessions_authenticated_after_creation
        CHECK (authenticated_at IS NULL OR authenticated_at >= created_at)
);

CREATE INDEX sessions_user_id_idx ON sessions (user_id);
CREATE INDEX sessions_expires_at_idx ON sessions (expires_at);

COMMENT ON TABLE sessions IS
    'Server-side sessions (ADR-0024): SHA-256 of the cookie token, 30-day absolute and 7-day idle limits.';

-- ── Passkeys (WebAuthn) ──────────────────────────────────────────────────────

CREATE TABLE webauthn_credentials (
    id            uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id       uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- The authenticator's credential id (WebAuthn allows up to 1,023 bytes).
    credential_id bytea       NOT NULL CHECK (octet_length(credential_id) BETWEEN 1 AND 1023),
    -- The credential as serialized by webauthn-rs (`Passkey`): public key, signature
    -- counter, flags. Public material only.
    passkey       jsonb       NOT NULL CHECK (jsonb_typeof(passkey) = 'object'),
    -- The user's label for it ("iPhone", "YubiKey").
    name          text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 60),
    created_at    timestamptz NOT NULL DEFAULT now(),
    last_used_at  timestamptz,
    CONSTRAINT webauthn_credentials_credential_id_unique UNIQUE (credential_id)
);

CREATE INDEX webauthn_credentials_user_id_idx ON webauthn_credentials (user_id);

-- Server-side state of a WebAuthn ceremony, between its `options` and `verify` calls.
-- A registration belongs to a user; a sign-in ceremony starts before anyone is known.
CREATE TABLE webauthn_challenges (
    id         uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    purpose    text        NOT NULL CHECK (purpose IN ('registration', 'authentication')),
    user_id    uuid        REFERENCES users (id) ON DELETE CASCADE,
    -- webauthn-rs ceremony state (`PasskeyRegistration`, `DiscoverableAuthentication`).
    state      jsonb       NOT NULL CHECK (jsonb_typeof(state) = 'object'),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    CONSTRAINT webauthn_challenges_lifetime
        CHECK (expires_at > created_at AND expires_at <= created_at + interval '10 minutes'),
    CONSTRAINT webauthn_challenges_registration_has_user
        CHECK (purpose <> 'registration' OR user_id IS NOT NULL)
);

CREATE INDEX webauthn_challenges_user_id_idx ON webauthn_challenges (user_id);
CREATE INDEX webauthn_challenges_expires_at_idx ON webauthn_challenges (expires_at);

-- ── TOTP and recovery codes ──────────────────────────────────────────────────

-- At most one authenticator app per user.
CREATE TABLE totp_secrets (
    user_id        uuid        PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    -- Version of the user's data key that sealed secret_enc (also in its header).
    key_version    smallint    NOT NULL CHECK (key_version BETWEEN 1 AND 255),
    -- The shared secret sealed with the user's data key (ADR-0007), bound to
    -- (owner = user_id, table 'totp_secrets', column 'secret_enc', row = user_id).
    secret_enc     bytea       NOT NULL CHECK (is_sealed_v1(secret_enc)),
    created_at     timestamptz NOT NULL DEFAULT now(),
    -- NULL until the user proves the app is set up by entering a first code.
    confirmed_at   timestamptz,
    -- Time step of the last accepted code: a code is never accepted twice.
    last_used_step bigint      CHECK (last_used_step >= 0)
);

-- Ten single-use codes, shown once. Regenerating replaces the whole set.
CREATE TABLE recovery_codes (
    id         uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id    uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- Argon2id PHC string. The code itself is never stored.
    code_hash  text        NOT NULL
        CHECK (code_hash LIKE '$argon2id$%' AND char_length(code_hash) <= 200),
    created_at timestamptz NOT NULL DEFAULT now(),
    used_at    timestamptz
);

CREATE INDEX recovery_codes_user_id_idx ON recovery_codes (user_id);

-- ── Enrollment links ─────────────────────────────────────────────────────────

-- One-time links that let an account register its first factors: the founder's
-- (`api admin create-founder`) and any account created before its owner has a factor.
CREATE TABLE enrollment_tokens (
    id         uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id    uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    token_hash bytea       NOT NULL CHECK (octet_length(token_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    used_at    timestamptz,
    revoked_at timestamptz,
    CONSTRAINT enrollment_tokens_token_hash_unique UNIQUE (token_hash),
    CONSTRAINT enrollment_tokens_lifetime
        CHECK (expires_at > created_at AND expires_at <= created_at + interval '24 hours'),
    CONSTRAINT enrollment_tokens_used_or_revoked CHECK (used_at IS NULL OR revoked_at IS NULL)
);

-- At most one open link per account: issuing a new one must revoke the previous first.
CREATE UNIQUE INDEX enrollment_tokens_one_open_per_user
    ON enrollment_tokens (user_id) WHERE used_at IS NULL AND revoked_at IS NULL;
