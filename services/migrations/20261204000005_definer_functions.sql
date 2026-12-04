-- Lookups that happen before anyone is signed in (ADR-0025).
--
-- Row-level security shows nothing to a transaction that acts for no user, yet a few
-- questions must be answered before we know who is asking: whose session is this
-- cookie, does this email have an account, what does this invite link point to. Each
-- one goes through a narrow SECURITY DEFINER function owned by pfl_migrator (which
-- bypasses RLS) that:
--   * does exactly one thing and returns only the columns its caller needs;
--   * takes a secret (a token hash) or acts only for app_current_user_id(), so it can't
--     be used to list or probe other users' rows;
--   * pins search_path (pg_catalog first, pg_temp last) and qualifies every name;
--   * is executable only by the service role that needs it (PUBLIC's default EXECUTE
--     right is revoked by the default privileges set in 20261204000001).
-- Each function is an opening in the wall: few, reviewed like API routes, and tested in
-- pfl-db tests/definer_functions.rs.

-- ── Sessions ─────────────────────────────────────────────────────────────────

-- The session behind a cookie, if it is still valid: not past its absolute expiry and
-- used within the last 7 days (idle timeout, ADR-0024). Marks it as seen, at most once a
-- minute so a busy session doesn't write on every request.
CREATE FUNCTION auth_resolve_session(p_token_hash bytea)
    RETURNS TABLE (
        session_id uuid,
        user_id uuid,
        stage text,
        authenticated_at timestamptz,
        expires_at timestamptz
    )
    LANGUAGE sql VOLATILE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
AS $$
    WITH found AS (
        SELECT s.id, s.user_id, s.stage, s.authenticated_at, s.expires_at, s.last_seen_at
        FROM public.sessions AS s
        WHERE s.token_hash = p_token_hash
          AND s.expires_at > now()
          AND s.last_seen_at > now() - interval '7 days'
    ),
    touched AS (
        UPDATE public.sessions AS s
        SET last_seen_at = now()
        FROM found AS f
        WHERE s.id = f.id AND f.last_seen_at < now() - interval '1 minute'
    )
    SELECT f.id, f.user_id, f.stage, f.authenticated_at, f.expires_at FROM found AS f;
$$;

GRANT EXECUTE ON FUNCTION auth_resolve_session(bytea) TO pfl_api;

-- ── Accounts ─────────────────────────────────────────────────────────────────

-- The account registered under an email, whatever its case. The api never reveals the
-- answer to the caller (magic-link requests always answer 202).
CREATE FUNCTION auth_find_user_by_email(p_email text) RETURNS uuid
    LANGUAGE sql STABLE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
    RETURN (SELECT u.id FROM public.users AS u WHERE lower(u.email) = lower(p_email));

GRANT EXECUTE ON FUNCTION auth_find_user_by_email(text) TO pfl_api;

-- How many accounts exist. Only `api admin create-founder` asks, to refuse to run on an
-- installation that already has people in it (ADR-0023).
CREATE FUNCTION admin_account_count() RETURNS bigint
    LANGUAGE sql STABLE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
    RETURN (SELECT count(*) FROM public.users);

GRANT EXECUTE ON FUNCTION admin_account_count() TO pfl_api;

-- ── One-time tokens ──────────────────────────────────────────────────────────

-- Uses an enrollment link: marks it used and returns its account, or NULL when the link
-- is unknown, expired, revoked or already used. Single use is atomic: two concurrent
-- calls with the same token can't both succeed.
CREATE FUNCTION auth_consume_enrollment_token(p_token_hash bytea) RETURNS uuid
    LANGUAGE sql VOLATILE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
AS $$
    UPDATE public.enrollment_tokens AS t
    SET used_at = now()
    WHERE t.token_hash = p_token_hash
      AND t.used_at IS NULL
      AND t.revoked_at IS NULL
      AND t.expires_at > now()
    RETURNING t.user_id;
$$;

GRANT EXECUTE ON FUNCTION auth_consume_enrollment_token(bytea) TO pfl_api;

-- Uses a magic link: marks it used and says what it was for. No row when the link is
-- unknown, expired or already used.
--   sign_in:      user_id is the account signing in.
--   join_request: join_request_id and the request's email, display name and locale
--                 (NULL when the request is no longer pending); user_id is the existing
--                 account with that email, or NULL when the requester is new.
CREATE FUNCTION auth_consume_magic_link(p_token_hash bytea)
    RETURNS TABLE (
        purpose text,
        user_id uuid,
        join_request_id uuid,
        email text,
        display_name text,
        locale text
    )
    LANGUAGE sql VOLATILE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
AS $$
    WITH consumed AS (
        UPDATE public.magic_link_tokens AS t
        SET used_at = now()
        WHERE t.token_hash = p_token_hash AND t.used_at IS NULL AND t.expires_at > now()
        RETURNING t.purpose, t.user_id, t.join_request_id
    )
    SELECT c.purpose,
           coalesce(c.user_id, u.id),
           c.join_request_id,
           j.email,
           j.display_name,
           j.locale
    FROM consumed AS c
    LEFT JOIN public.join_requests AS j
           ON j.id = c.join_request_id AND j.status = 'pending'
    LEFT JOIN public.users AS u
           ON lower(u.email) = lower(j.email);
$$;

GRANT EXECUTE ON FUNCTION auth_consume_magic_link(bytea) TO pfl_api;

-- ── Passkey sign-in ──────────────────────────────────────────────────────────

-- Reads back and deletes the state of an anonymous passkey sign-in ceremony. NULL when
-- unknown, expired, or not an anonymous sign-in ceremony. Single use.
CREATE FUNCTION auth_take_webauthn_challenge(p_challenge_id uuid) RETURNS jsonb
    LANGUAGE sql VOLATILE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
AS $$
    DELETE FROM public.webauthn_challenges AS c
    WHERE c.id = p_challenge_id
      AND c.purpose = 'authentication'
      AND c.user_id IS NULL
      AND c.expires_at > now()
    RETURNING c.state;
$$;

GRANT EXECUTE ON FUNCTION auth_take_webauthn_challenge(uuid) TO pfl_api;

-- The passkeys (public keys) of the account a discoverable credential names, so the api
-- can verify the signature before it knows the user is genuine.
CREATE FUNCTION auth_passkeys_for_user(p_user_id uuid)
    RETURNS TABLE (credential_id bytea, passkey jsonb)
    LANGUAGE sql STABLE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT c.credential_id, c.passkey
    FROM public.webauthn_credentials AS c
    WHERE c.user_id = p_user_id;
$$;

GRANT EXECUTE ON FUNCTION auth_passkeys_for_user(uuid) TO pfl_api;

-- ── Invitations ──────────────────────────────────────────────────────────────

-- What an invite link shows before sign-in (ADR-0026): the circle's name and who issued
-- the link while it is valid; only the status once it has expired; nothing at all for an
-- unknown or revoked link.
CREATE FUNCTION invite_preview(p_token_hash bytea)
    RETURNS TABLE (status text, circle_name text, inviter_display_name text)
    LANGUAGE sql STABLE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT CASE WHEN i.expires_at > now() THEN 'valid' ELSE 'expired' END,
           CASE WHEN i.expires_at > now() THEN c.name END,
           CASE WHEN i.expires_at > now() THEN u.display_name END
    FROM public.circle_invites AS i
    JOIN public.circles AS c ON c.id = i.circle_id
    LEFT JOIN public.users AS u ON u.id = i.created_by
    WHERE i.token_hash = p_token_hash AND i.revoked_at IS NULL;
$$;

GRANT EXECUTE ON FUNCTION invite_preview(bytea) TO pfl_api;

-- Asks to join through an invite link: records a pending join request (or reuses the
-- open one for the same email) and the magic link that will verify its email. Returns
-- the request and its circle's name, or no row when the link is not valid or the email
-- already belongs to a member. The api answers 202 either way.
CREATE FUNCTION invite_request_to_join(
    p_invite_token_hash bytea,
    p_email text,
    p_display_name text,
    p_locale text,
    p_magic_token_hash bytea,
    p_magic_expires_at timestamptz
)
    RETURNS TABLE (request_id uuid, circle_name text)
    LANGUAGE plpgsql VOLATILE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_circle_id   uuid;
    v_invite_id   uuid;
    v_circle_name text;
    v_request_id  uuid;
BEGIN
    SELECT i.id, i.circle_id, c.name
      INTO v_invite_id, v_circle_id, v_circle_name
    FROM public.circle_invites AS i
    JOIN public.circles AS c ON c.id = i.circle_id
    WHERE i.token_hash = p_invite_token_hash
      AND i.revoked_at IS NULL
      AND i.expires_at > now();
    IF NOT FOUND THEN
        RETURN;
    END IF;

    IF EXISTS (
        SELECT 1
        FROM public.circle_members AS m
        JOIN public.users AS u ON u.id = m.user_id
        WHERE m.circle_id = v_circle_id AND lower(u.email) = lower(p_email)
    ) THEN
        RETURN;
    END IF;

    INSERT INTO public.join_requests AS j (circle_id, invite_id, email, display_name, locale)
    VALUES (v_circle_id, v_invite_id, p_email, p_display_name, p_locale)
    ON CONFLICT (circle_id, lower(email)) WHERE status = 'pending' DO NOTHING
    RETURNING j.id INTO v_request_id;

    IF v_request_id IS NULL THEN
        SELECT j.id INTO v_request_id
        FROM public.join_requests AS j
        WHERE j.circle_id = v_circle_id
          AND lower(j.email) = lower(p_email)
          AND j.status = 'pending';
    END IF;

    INSERT INTO public.magic_link_tokens (token_hash, purpose, join_request_id, expires_at)
    VALUES (p_magic_token_hash, 'join_request', v_request_id, p_magic_expires_at);

    request_id := v_request_id;
    circle_name := v_circle_name;
    RETURN NEXT;
END;
$$;

GRANT EXECUTE ON FUNCTION
    invite_request_to_join(bytea, text, text, text, bytea, timestamptz) TO pfl_api;

-- Records that the current user (app.user_id) verified the email of a pending join
-- request through its magic link: links the request to their account. Refuses (false)
-- unless the account's email is the request's email.
CREATE FUNCTION auth_verify_join_request(p_join_request_id uuid) RETURNS boolean
    LANGUAGE sql VOLATILE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
AS $$
    WITH verified AS (
        UPDATE public.join_requests AS j
        SET user_id = u.id, email_verified_at = now()
        FROM public.users AS u
        WHERE j.id = p_join_request_id
          AND j.status = 'pending'
          AND j.email_verified_at IS NULL
          AND u.id = public.app_current_user_id()
          AND lower(u.email) = lower(j.email)
        RETURNING j.id
    )
    SELECT EXISTS (SELECT 1 FROM verified);
$$;

GRANT EXECUTE ON FUNCTION auth_verify_join_request(uuid) TO pfl_api;

-- Who to notify about a join request the current user just verified: the circle's
-- admins (join_request_received email). Empty unless the request is the caller's own,
-- pending and verified.
CREATE FUNCTION join_request_admin_recipients(p_join_request_id uuid)
    RETURNS TABLE (user_id uuid, email text, display_name text, locale text)
    LANGUAGE sql STABLE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT u.id, u.email, u.display_name, u.locale
    FROM public.join_requests AS j
    JOIN public.circle_members AS m ON m.circle_id = j.circle_id AND m.role = 'admin'
    JOIN public.users AS u ON u.id = m.user_id
    WHERE j.id = p_join_request_id
      AND j.user_id = public.app_current_user_id()
      AND j.status = 'pending'
      AND j.email_verified_at IS NOT NULL;
$$;

GRANT EXECUTE ON FUNCTION join_request_admin_recipients(uuid) TO pfl_api;

-- ── Housekeeping (worker) ────────────────────────────────────────────────────

-- Deletes what can never be used again: expired or idle sessions, expired one-time
-- links and ceremony states. Returns the number of rows deleted.
CREATE FUNCTION auth_purge_expired() RETURNS bigint
    LANGUAGE sql VOLATILE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
AS $$
    WITH s AS (
        DELETE FROM public.sessions
        WHERE expires_at <= now() OR last_seen_at <= now() - interval '7 days'
        RETURNING 1
    ),
    m AS (DELETE FROM public.magic_link_tokens WHERE expires_at <= now() RETURNING 1),
    e AS (DELETE FROM public.enrollment_tokens WHERE expires_at <= now() RETURNING 1),
    w AS (DELETE FROM public.webauthn_challenges WHERE expires_at <= now() RETURNING 1)
    SELECT (SELECT count(*) FROM s) + (SELECT count(*) FROM m)
         + (SELECT count(*) FROM e) + (SELECT count(*) FROM w);
$$;

GRANT EXECUTE ON FUNCTION auth_purge_expired() TO pfl_worker;
