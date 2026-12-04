-- Invitation links, join requests (ADR-0026) and magic links (ADR-0006).
--
-- An invite link only lets someone *ask* to join. The requester proves their email with
-- a magic link, creates an account (or signs in), and a circle admin approves or rejects
-- the request. Only an approved request makes someone a member.

-- Who created the circle. Founding a circle is the only way to become a member without
-- an approved join request (see the circle_members policies).
ALTER TABLE circles
    ADD COLUMN created_by uuid REFERENCES users (id) ON DELETE SET NULL;

-- ── Invite links ─────────────────────────────────────────────────────────────

CREATE TABLE circle_invites (
    id         uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    circle_id  uuid        NOT NULL REFERENCES circles (id) ON DELETE CASCADE,
    -- SHA-256 of the 256-bit token in the link; a leaked dump holds no working link.
    token_hash bytea       NOT NULL CHECK (octet_length(token_hash) = 32),
    created_by uuid        REFERENCES users (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz,
    CONSTRAINT circle_invites_token_hash_unique UNIQUE (token_hash),
    CONSTRAINT circle_invites_lifetime
        CHECK (expires_at > created_at AND expires_at <= created_at + interval '7 days')
);

-- One live link per circle: regenerating revokes the previous link first.
CREATE UNIQUE INDEX circle_invites_one_live_per_circle
    ON circle_invites (circle_id) WHERE revoked_at IS NULL;

-- ── Join requests ────────────────────────────────────────────────────────────

CREATE TABLE join_requests (
    id                uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    circle_id         uuid        NOT NULL REFERENCES circles (id) ON DELETE CASCADE,
    invite_id         uuid        REFERENCES circle_invites (id) ON DELETE SET NULL,
    -- What the requester typed. Shown to the circle's admins once verified.
    email             text        NOT NULL
        CHECK (char_length(email) BETWEEN 3 AND 254 AND email LIKE '_%@_%'),
    display_name      text        NOT NULL CHECK (char_length(display_name) BETWEEN 1 AND 60),
    locale            text        NOT NULL CHECK (locale IN ('fr', 'en')),
    -- Set together once the requester proved they control the email and has an
    -- account: their existing one, or one created for them at that moment.
    user_id           uuid        REFERENCES users (id) ON DELETE CASCADE,
    email_verified_at timestamptz,
    status            text        NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'approved', 'rejected')),
    created_at        timestamptz NOT NULL DEFAULT now(),
    decided_at        timestamptz,
    decided_by        uuid        REFERENCES users (id) ON DELETE SET NULL,
    CONSTRAINT join_requests_verified_has_user
        CHECK ((email_verified_at IS NULL) = (user_id IS NULL)),
    CONSTRAINT join_requests_decided
        CHECK ((status = 'pending') = (decided_at IS NULL)),
    CONSTRAINT join_requests_approved_is_verified
        CHECK (status <> 'approved' OR email_verified_at IS NOT NULL)
);

-- One open request per person and circle, whatever the case of the email.
CREATE UNIQUE INDEX join_requests_one_pending
    ON join_requests (circle_id, lower(email)) WHERE status = 'pending';
CREATE INDEX join_requests_circle_status_idx ON join_requests (circle_id, status);
CREATE INDEX join_requests_user_id_idx ON join_requests (user_id);

COMMENT ON TABLE join_requests IS
    'Asking to join a circle through an invite link (ADR-0026). Only an approved request adds a member.';

-- ── Magic links ──────────────────────────────────────────────────────────────

-- sign_in:      first factor of a sign-in; a TOTP or recovery code follows.
-- join_request: proves the email of a join request; then sign-in or enrollment.
CREATE TABLE magic_link_tokens (
    id              uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    token_hash      bytea       NOT NULL CHECK (octet_length(token_hash) = 32),
    purpose         text        NOT NULL CHECK (purpose IN ('sign_in', 'join_request')),
    user_id         uuid        REFERENCES users (id) ON DELETE CASCADE,
    join_request_id uuid        REFERENCES join_requests (id) ON DELETE CASCADE,
    created_at      timestamptz NOT NULL DEFAULT now(),
    expires_at      timestamptz NOT NULL,
    used_at         timestamptz,
    CONSTRAINT magic_link_tokens_token_hash_unique UNIQUE (token_hash),
    CONSTRAINT magic_link_tokens_lifetime
        CHECK (expires_at > created_at AND expires_at <= created_at + interval '15 minutes'),
    CONSTRAINT magic_link_tokens_subject CHECK (
        (purpose = 'sign_in' AND user_id IS NOT NULL AND join_request_id IS NULL)
        OR (purpose = 'join_request' AND join_request_id IS NOT NULL AND user_id IS NULL)
    )
);

CREATE INDEX magic_link_tokens_user_id_idx ON magic_link_tokens (user_id);
CREATE INDEX magic_link_tokens_join_request_id_idx ON magic_link_tokens (join_request_id);
CREATE INDEX magic_link_tokens_expires_at_idx ON magic_link_tokens (expires_at);

-- ── Outbox: forget personal data once a job is finished ─────────────────────

-- Some payloads must carry personal data or a secret for a short while: an email job
-- holds the recipient's address and the link it sends. The producer lists those keys
-- here and the worker removes them from the payload as soon as the job is done or
-- dead-lettered, so they don't outlive the job.
ALTER TABLE outbox
    ADD COLUMN scrub_keys text[] NOT NULL DEFAULT '{}'
        CHECK (cardinality(scrub_keys) <= 16);

COMMENT ON COLUMN outbox.scrub_keys IS
    'Payload keys removed when the job is done or dead-lettered (personal data, one-time links).';
