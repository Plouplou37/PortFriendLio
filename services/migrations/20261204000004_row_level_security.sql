-- Row-level security: the database's own authorization net (ADR-0020, ADR-0025).
--
-- Every table holding user or circle data has RLS enabled *and forced*. Policies are
-- written for every role (no `TO` clause): the rules about whose rows a transaction may
-- touch are the same whoever asks, and the grants at the end of this file decide which
-- service may touch which table at all. pfl_migrator bypasses RLS; pfl_api and
-- pfl_worker never do.
--
-- Every rule keys on app_current_user_id(): without `app.user_id`, no row is visible
-- and no row can be written.
--
-- The outbox is the one exception: a system queue that holds no user rows. The api may
-- only append to it and the worker may only process it (grants below).
--
-- Writing a policy for a new table:
--   1. ALTER TABLE t ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
--   2. one policy per command (SELECT, INSERT, UPDATE, DELETE) the services need,
--      keyed on app_current_user_id() or app_circle_role(circle_id);
--   3. GRANT exactly those commands (columns, for UPDATE) to the role that needs them;
--   4. add the table to the RLS tests (pfl-db tests/rls.rs); the catalogue test fails
--      until every table is covered.
-- A policy must never query its own table directly (that recurses): go through a
-- SECURITY DEFINER helper like the ones below.

-- ── Helpers used inside policies ─────────────────────────────────────────────
-- SECURITY DEFINER, owned by pfl_migrator, so they read membership without recursing
-- into the circle_members policies. Each answers one question about the *current* user
-- only, never about an arbitrary one.

-- The current user's role in a circle: 'admin', 'member', or NULL when not a member.
CREATE FUNCTION app_circle_role(p_circle_id uuid) RETURNS text
    LANGUAGE sql STABLE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
    RETURN (
        SELECT m.role
        FROM public.circle_members AS m
        WHERE m.circle_id = p_circle_id AND m.user_id = public.app_current_user_id()
    );

-- True when the current user and p_user_id are members of at least one same circle.
CREATE FUNCTION app_shares_circle_with(p_user_id uuid) RETURNS boolean
    LANGUAGE sql STABLE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
    RETURN EXISTS (
        SELECT 1
        FROM public.circle_members AS mine
        JOIN public.circle_members AS theirs ON theirs.circle_id = mine.circle_id
        WHERE mine.user_id = public.app_current_user_id() AND theirs.user_id = p_user_id
    );

-- True when the current user created the circle and it has no member yet: the one case
-- where someone becomes a member (its first admin) without an approved join request.
CREATE FUNCTION app_can_found_circle(p_circle_id uuid) RETURNS boolean
    LANGUAGE sql STABLE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
    RETURN EXISTS (
        SELECT 1
        FROM public.circles AS c
        WHERE c.id = p_circle_id
          AND c.created_by = public.app_current_user_id()
          AND NOT EXISTS (SELECT 1 FROM public.circle_members AS m WHERE m.circle_id = c.id)
    );

GRANT EXECUTE ON FUNCTION
    app_circle_role(uuid), app_shares_circle_with(uuid), app_can_found_circle(uuid)
    TO pfl_api, pfl_worker;

-- ── Accounts ─────────────────────────────────────────────────────────────────

ALTER TABLE users ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
-- Yourself, and the people you share a circle with (their names, never more: the api
-- serializes only what each response needs).
CREATE POLICY users_select ON users FOR SELECT
    USING (id = app_current_user_id() OR app_shares_circle_with(id));
-- An account is created inside a transaction acting for its new id.
CREATE POLICY users_insert ON users FOR INSERT
    WITH CHECK (id = app_current_user_id());
CREATE POLICY users_update ON users FOR UPDATE
    USING (id = app_current_user_id()) WITH CHECK (id = app_current_user_id());

ALTER TABLE user_keys ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
-- Only the owner's own data key can ever be unwrapped in a transaction acting for them,
-- so a handler bug cannot decrypt another user's amounts.
CREATE POLICY user_keys_select ON user_keys FOR SELECT
    USING (user_id = app_current_user_id());
CREATE POLICY user_keys_insert ON user_keys FOR INSERT
    WITH CHECK (user_id = app_current_user_id());

-- ── Sign-in material: strictly the owner's ───────────────────────────────────

ALTER TABLE sessions ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
CREATE POLICY sessions_owner ON sessions FOR ALL
    USING (user_id = app_current_user_id()) WITH CHECK (user_id = app_current_user_id());

ALTER TABLE webauthn_credentials ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
CREATE POLICY webauthn_credentials_owner ON webauthn_credentials FOR ALL
    USING (user_id = app_current_user_id()) WITH CHECK (user_id = app_current_user_id());

ALTER TABLE webauthn_challenges ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
CREATE POLICY webauthn_challenges_owner ON webauthn_challenges FOR ALL
    USING (user_id = app_current_user_id()) WITH CHECK (user_id = app_current_user_id());
-- A passkey sign-in starts before anyone is known. Its state is read back (and deleted)
-- only through auth_take_webauthn_challenge().
CREATE POLICY webauthn_challenges_anonymous_insert ON webauthn_challenges FOR INSERT
    WITH CHECK (user_id IS NULL AND purpose = 'authentication');

ALTER TABLE totp_secrets ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
CREATE POLICY totp_secrets_owner ON totp_secrets FOR ALL
    USING (user_id = app_current_user_id()) WITH CHECK (user_id = app_current_user_id());

ALTER TABLE recovery_codes ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
CREATE POLICY recovery_codes_owner ON recovery_codes FOR ALL
    USING (user_id = app_current_user_id()) WITH CHECK (user_id = app_current_user_id());

ALTER TABLE enrollment_tokens ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
CREATE POLICY enrollment_tokens_owner ON enrollment_tokens FOR ALL
    USING (user_id = app_current_user_id()) WITH CHECK (user_id = app_current_user_id());

-- Write-only for the services: a magic link is consumed by its hash through
-- auth_consume_magic_link(), never read back.
ALTER TABLE magic_link_tokens ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
CREATE POLICY magic_link_tokens_insert ON magic_link_tokens FOR INSERT
    WITH CHECK (purpose = 'sign_in' AND user_id = app_current_user_id());

-- ── Circles ──────────────────────────────────────────────────────────────────

ALTER TABLE circles ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
CREATE POLICY circles_select ON circles FOR SELECT
    USING (app_circle_role(id) IS NOT NULL);
-- Its creator is not a member yet when the row is written: generate the id in the
-- api and insert without RETURNING (RETURNING would have to pass circles_select).
CREATE POLICY circles_insert ON circles FOR INSERT
    WITH CHECK (created_by = app_current_user_id());
CREATE POLICY circles_update ON circles FOR UPDATE
    USING (app_circle_role(id) = 'admin') WITH CHECK (app_circle_role(id) = 'admin');

ALTER TABLE circle_members ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
CREATE POLICY circle_members_select ON circle_members FOR SELECT
    USING (app_circle_role(circle_id) IS NOT NULL);
-- Two ways in, and only two: the founder of an empty circle becomes its admin, or an
-- admin adds someone whose join request they approved.
CREATE POLICY circle_members_insert ON circle_members FOR INSERT
    WITH CHECK (
        (user_id = app_current_user_id() AND role = 'admin' AND app_can_found_circle(circle_id))
        OR (
            app_circle_role(circle_id) = 'admin'
            AND role = 'member'
            AND EXISTS (
                SELECT 1 FROM join_requests AS j
                WHERE j.circle_id = circle_members.circle_id
                  AND j.user_id = circle_members.user_id
                  AND j.status = 'approved'
            )
        )
    );
CREATE POLICY circle_members_update ON circle_members FOR UPDATE
    USING (app_circle_role(circle_id) = 'admin') WITH CHECK (app_circle_role(circle_id) = 'admin');
-- Admins remove members; anyone may leave.
CREATE POLICY circle_members_delete ON circle_members FOR DELETE
    USING (app_circle_role(circle_id) = 'admin' OR user_id = app_current_user_id());

ALTER TABLE circle_invites ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
CREATE POLICY circle_invites_select ON circle_invites FOR SELECT
    USING (app_circle_role(circle_id) = 'admin');
CREATE POLICY circle_invites_insert ON circle_invites FOR INSERT
    WITH CHECK (app_circle_role(circle_id) = 'admin' AND created_by = app_current_user_id());
CREATE POLICY circle_invites_update ON circle_invites FOR UPDATE
    USING (app_circle_role(circle_id) = 'admin') WITH CHECK (app_circle_role(circle_id) = 'admin');

ALTER TABLE join_requests ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
-- The circle's admins, and the requester once verified. Requests are created and
-- verified through invite_request_to_join() and auth_verify_join_request().
CREATE POLICY join_requests_select ON join_requests FOR SELECT
    USING (app_circle_role(circle_id) = 'admin' OR user_id = app_current_user_id());
CREATE POLICY join_requests_update ON join_requests FOR UPDATE
    USING (app_circle_role(circle_id) = 'admin') WITH CHECK (app_circle_role(circle_id) = 'admin');

-- ── Portfolios and the ledger ────────────────────────────────────────────────

ALTER TABLE portfolios ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
-- The owner, and members of a circle the portfolio is shared with.
CREATE POLICY portfolios_select ON portfolios FOR SELECT
    USING (
        owner_id = app_current_user_id()
        OR EXISTS (
            SELECT 1 FROM portfolio_shares AS s
            WHERE s.portfolio_id = portfolios.id AND app_circle_role(s.circle_id) IS NOT NULL
        )
    );
CREATE POLICY portfolios_insert ON portfolios FOR INSERT
    WITH CHECK (owner_id = app_current_user_id());
CREATE POLICY portfolios_update ON portfolios FOR UPDATE
    USING (owner_id = app_current_user_id()) WITH CHECK (owner_id = app_current_user_id());

ALTER TABLE portfolio_shares ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
CREATE POLICY portfolio_shares_select ON portfolio_shares FOR SELECT
    USING (owner_id = app_current_user_id() OR app_circle_role(circle_id) IS NOT NULL);
CREATE POLICY portfolio_shares_insert ON portfolio_shares FOR INSERT
    WITH CHECK (owner_id = app_current_user_id());
CREATE POLICY portfolio_shares_delete ON portfolio_shares FOR DELETE
    USING (owner_id = app_current_user_id());

ALTER TABLE ledger_entries ENABLE ROW LEVEL SECURITY, FORCE ROW LEVEL SECURITY;
-- Members of a sharing circle see the entries' metadata. The amounts stay sealed: only
-- the owner's data key opens them, and user_keys shows it to the owner alone.
CREATE POLICY ledger_entries_select ON ledger_entries FOR SELECT
    USING (
        owner_id = app_current_user_id()
        OR EXISTS (
            SELECT 1 FROM portfolio_shares AS s
            WHERE s.portfolio_id = ledger_entries.portfolio_id
              AND app_circle_role(s.circle_id) IS NOT NULL
        )
    );
CREATE POLICY ledger_entries_insert ON ledger_entries FOR INSERT
    WITH CHECK (owner_id = app_current_user_id());
-- No UPDATE or DELETE policy and no such grant: three walls (grant, policy, trigger)
-- keep the ledger append-only (ADR-0009).

-- ── Grants: pfl_api ──────────────────────────────────────────────────────────
-- Columns are listed for UPDATE so a handler can only change what its feature owns.

GRANT SELECT, INSERT ON users TO pfl_api;
GRANT UPDATE (display_name, locale) ON users TO pfl_api;
GRANT SELECT, INSERT ON user_keys TO pfl_api;

GRANT SELECT, INSERT, DELETE ON sessions TO pfl_api;
GRANT UPDATE (last_seen_at, authenticated_at) ON sessions TO pfl_api;
GRANT SELECT, INSERT, DELETE ON webauthn_credentials TO pfl_api;
GRANT UPDATE (passkey, name, last_used_at) ON webauthn_credentials TO pfl_api;
GRANT SELECT, INSERT, DELETE ON webauthn_challenges TO pfl_api;
GRANT SELECT, INSERT, DELETE ON totp_secrets TO pfl_api;
GRANT UPDATE (key_version, secret_enc, confirmed_at, last_used_step) ON totp_secrets TO pfl_api;
GRANT SELECT, INSERT, DELETE ON recovery_codes TO pfl_api;
GRANT UPDATE (used_at) ON recovery_codes TO pfl_api;
GRANT SELECT, INSERT ON enrollment_tokens TO pfl_api;
GRANT UPDATE (revoked_at) ON enrollment_tokens TO pfl_api;
GRANT INSERT ON magic_link_tokens TO pfl_api;

GRANT SELECT, INSERT ON circles TO pfl_api;
GRANT UPDATE (name) ON circles TO pfl_api;
GRANT SELECT, INSERT, DELETE ON circle_members TO pfl_api;
GRANT UPDATE (role) ON circle_members TO pfl_api;
GRANT SELECT, INSERT ON circle_invites TO pfl_api;
GRANT UPDATE (revoked_at) ON circle_invites TO pfl_api;
GRANT SELECT ON join_requests TO pfl_api;
GRANT UPDATE (status, decided_at, decided_by) ON join_requests TO pfl_api;

GRANT SELECT, INSERT ON portfolios TO pfl_api;
GRANT UPDATE (name) ON portfolios TO pfl_api;
GRANT SELECT, INSERT, DELETE ON portfolio_shares TO pfl_api;
GRANT SELECT, INSERT ON ledger_entries TO pfl_api;

-- The api appends jobs; it never reads their payloads or changes them. `INSERT … ON
-- CONFLICT (idempotency_key) DO NOTHING RETURNING id` needs SELECT on those two columns.
GRANT INSERT ON outbox TO pfl_api;
GRANT SELECT (id, idempotency_key) ON outbox TO pfl_api;

-- ── Grants: pfl_worker ───────────────────────────────────────────────────────
-- The outbox, and nothing else yet. Handlers that act for a user get the grants they
-- need with their feature, and run under that user's app.user_id like the api.

GRANT SELECT ON outbox TO pfl_worker;
GRANT UPDATE (status, attempts, available_at, last_error, processed_at, dead_lettered_at, payload)
    ON outbox TO pfl_worker;
