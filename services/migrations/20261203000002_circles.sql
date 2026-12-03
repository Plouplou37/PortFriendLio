-- Circles: private, invite-only groups of friends (PRODUCT.md §6).

CREATE TABLE circles (
    id         uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    name       text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 80),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE circle_members (
    circle_id uuid        NOT NULL REFERENCES circles (id) ON DELETE CASCADE,
    user_id   uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role      text        NOT NULL DEFAULT 'member' CHECK (role IN ('admin', 'member')),
    joined_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (circle_id, user_id)
);

-- "Which circles am I in?" is the core of every authorization check and RLS policy.
CREATE INDEX circle_members_user_id_idx ON circle_members (user_id);

COMMENT ON TABLE circle_members IS
    'Membership decides who sees which portfolio (ADR-0020). Whoever creates a circle is its admin.';
