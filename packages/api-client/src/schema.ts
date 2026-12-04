/**
 * Generated from openapi.json by scripts/generate.mjs. Do not edit by hand:
 * run `pnpm --filter @portfriendlio/api-client generate` instead.
 */

export interface paths {
  '/api/auth/enroll': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Uses an enrollment link (the founder's, from `api admin create-founder`): sets an
     *     `enrollment` session cookie to register the account's first factors.
     */
    post: operations['enroll'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/auth/logout': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Signs out: deletes the session on the server and the cookie in the browser.
     * @description Idempotent: without a valid session it still answers 204 and clears the cookie.
     */
    post: operations['logout'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/auth/magic-link': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Sends a sign-in link to the account's email, if there is one.
     * @description Always answers 202, whether or not the email has an account, so the form can't be
     *     used to find out who is a member (ADR-0023). Rate-limited per address and per IP.
     */
    post: operations['request_magic_link'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/auth/magic-link/verify': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Uses a magic link (sign-in, or the email check of a join request).
     * @description Sets a short-lived session cookie for the next step: `second_factor` (`next: totp` or
     *     `passkey`) or `enrollment` (`next: enroll`, a newcomer from a join request).
     */
    post: operations['verify_magic_link'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/auth/passkey/login/options': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /** Starts a passkey sign-in (discoverable credential: no email needed). */
    post: operations['passkey_login_options'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/auth/passkey/login/verify': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Finishes a passkey sign-in. With an active session of the same account, it is a
     *     step-up instead and refreshes `authenticated_at`.
     */
    post: operations['passkey_login_verify'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/auth/passkey/register/options': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Starts registering a passkey: a new account's first factor (`enrollment` session), or
     *     one more for a signed-in user who re-authenticated in the last 10 minutes.
     */
    post: operations['passkey_register_options'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/auth/passkey/register/verify': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Finishes registering a passkey. During enrollment, it completes the account: the
     *     answer sets an active session cookie.
     */
    post: operations['passkey_register_verify'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/auth/recovery-codes': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Issues ten new recovery codes (shown once) and voids the previous ones. Needs a
     *     re-authentication in the last 10 minutes; right after enrollment, that is the case.
     */
    post: operations['regenerate_recovery_codes'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/auth/recovery/verify': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Finishes a sign-in with a recovery code instead of the authenticator app. The code
     *     is used up.
     */
    post: operations['verify_recovery_code'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/auth/totp/confirm': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Confirms the authenticator app with a first code. During enrollment, it completes the
     *     account: the answer sets an active session cookie.
     */
    post: operations['confirm_totp'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/auth/totp/enroll': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Starts setting up an authenticator app; replaces an unconfirmed one. The secret is
     *     stored sealed with the account's data key (ADR-0007).
     */
    post: operations['enroll_totp'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/auth/totp/verify': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Checks an authenticator-app code: finishes a sign-in (`second_factor` session), or
     *     re-authenticates a signed-in user (step-up, refreshes `authenticated_at`).
     */
    post: operations['verify_totp'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/circles': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    /** The caller's circles. */
    get: operations['list_circles'];
    put?: never;
    /** Creates a circle; the caller becomes its first admin. */
    post: operations['create_circle'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/circles/{id}': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    /** One of the caller's circles. */
    get: operations['get_circle'];
    put?: never;
    post?: never;
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/circles/{id}/invites': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    /** The circle's live invite link, if any (admins). */
    get: operations['list_invites'];
    put?: never;
    /**
     * Creates the circle's invite link (admins), valid 7 days. Regenerating: the previous
     *     link is revoked in the same transaction.
     */
    post: operations['create_invite'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/circles/{id}/invites/{invite_id}': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    post?: never;
    /** Revokes an invite link (admins). Requests already made through it stay. */
    delete: operations['revoke_invite'];
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/circles/{id}/join-requests': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    /** Join requests waiting for a decision (admins). */
    get: operations['list_join_requests'];
    put?: never;
    post?: never;
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/circles/{id}/join-requests/{request_id}/approve': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /** Approves a join request (admins): the requester becomes a member and is told by email. */
    post: operations['approve_join_request'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/circles/{id}/join-requests/{request_id}/reject': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /** Rejects a join request (admins). The requester sees a neutral message. */
    post: operations['reject_join_request'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/circles/{id}/members': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    /** A circle's members, for its members. */
    get: operations['list_members'];
    put?: never;
    post?: never;
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/circles/{id}/members/{user_id}': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    post?: never;
    /**
     * Removes a member (admins), or leaves the circle (`user_id` = the caller). A circle
     *     always keeps at least one admin.
     */
    delete: operations['remove_member'];
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/health': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    /** The api process is up. Says nothing about its dependencies. */
    get: operations['live'];
    put?: never;
    post?: never;
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/health/ready': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    /**
     * The api can serve traffic: Postgres answers and its schema is the one this build
     *     expects.
     */
    get: operations['ready'];
    put?: never;
    post?: never;
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/invites/join-requests': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /**
     * Asks to join the link's circle. Sends a magic link to the email; using it verifies the
     *     address and continues with sign-in (existing account) or enrollment (newcomer). The
     *     circle's admins are told once the email is verified.
     * @description Always answers 202 for a well-formed request, whatever the link or the email, so it
     *     reveals nothing (an invalid link, an existing member). Rate-limited per link, per
     *     email and per IP.
     */
    post: operations['request_to_join'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/invites/preview': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /** What an invite link points to. */
    post: operations['preview_invite'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/me': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    /** Who is signed in. */
    get: operations['me'];
    put?: never;
    post?: never;
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/sessions': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    /** Where the user is signed in: their active sessions. */
    get: operations['list_sessions'];
    put?: never;
    post?: never;
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/sessions/{id}': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    post?: never;
    /**
     * Ends one of the user's sessions (another device, or this one). Ending the current
     *     session also deletes its cookie.
     */
    delete: operations['revoke_session'];
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/sessions/revoke-all': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    get?: never;
    put?: never;
    /** "Log out all my other devices": ends every session of the user but the current one. */
    post: operations['revoke_other_sessions'];
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
}
export type webhooks = Record<string, never>;
export interface components {
  schemas: {
    /** @description A circle, as seen by one of its members. */
    Circle: {
      /**
       * Format: date-time
       * @description When it was created.
       */
      created_at: string;
      /**
       * Format: uuid
       * @description Its id.
       */
      id: string;
      /**
       * Format: int32
       * @description How many members it has.
       * @example 6
       */
      member_count: number;
      /**
       * @description Its name.
       * @example Lunch club
       */
      name: string;
      /** @description The caller's role in it. */
      role: components['schemas']['CircleRole'];
    };
    /** @description A new circle. Its creator becomes its first admin. */
    CircleCreate: {
      /**
       * @description Its name.
       * @example Lunch club
       */
      name: string;
    };
    /** @description The caller's circles. */
    CircleList: {
      /** @description Sorted by name. */
      circles: components['schemas']['Circle'][];
    };
    /**
     * @description A member's role in a circle.
     * @enum {string}
     */
    CircleRole: 'admin' | 'member';
    /** @description The body of every error response. */
    ErrorBody: {
      /** @description What went wrong, as a stable code. */
      error: components['schemas']['ErrorCode'];
    };
    /**
     * @description Every error code the API returns. The web client switches on these, so a code, once
     *     published, keeps its meaning.
     * @enum {string}
     */
    ErrorCode:
      | 'invalid_request'
      | 'invalid_token'
      | 'invalid_code'
      | 'invalid_credential'
      | 'unauthenticated'
      | 'reauthentication_required'
      | 'bad_origin'
      | 'forbidden'
      | 'not_found'
      | 'method_not_allowed'
      | 'conflict'
      | 'last_admin'
      | 'unsupported_media_type'
      | 'rate_limited'
      | 'internal'
      | 'not_implemented';
    /** @description Liveness payload: `{"status":"ok","service":"api","version":"0.1.0"}`. */
    Health: {
      /**
       * @description Service name.
       * @example api
       */
      service: string;
      /**
       * @description Always `ok`: answering at all is the signal.
       * @example ok
       */
      status: string;
      /**
       * @description Semantic version of the running build.
       * @example 0.1.0
       */
      version: string;
    };
    /**
     * @description A live invite link, as its circle's admins see it (the link itself is shown only once,
     *     when created: only its hash is stored).
     */
    Invite: {
      /**
       * Format: date-time
       * @description When it was created.
       */
      created_at: string;
      /** @description Who created it, if they still have an account. */
      created_by_display_name?: string | null;
      /**
       * Format: date-time
       * @description When it stops working (7 days after creation).
       */
      expires_at: string;
      /**
       * Format: uuid
       * @description Its id, for `DELETE …/invites/{invite_id}`.
       */
      id: string;
    };
    /** @description A newly created invite link. The URL is shown this once. */
    InviteCreated: {
      /**
       * Format: date-time
       * @description When it stops working (7 days).
       */
      expires_at: string;
      /**
       * Format: uuid
       * @description Its id.
       */
      id: string;
      /**
       * @description The link to share: `https://<origin>/<locale>/invite?token=<token>`.
       * @example https://localhost:8443/fr/invite?token=xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
       */
      url: string;
    };
    /** @description A circle's live invite links: none, or one. */
    InviteList: {
      /** @description At most one: creating a link revokes the previous one. */
      invites: components['schemas']['Invite'][];
    };
    /**
     * @description What an invite link shows to someone not signed in: nothing about members or
     *     portfolios, and only the status once it has expired.
     */
    InvitePreview: {
      /**
       * @description The circle's name; `null` once expired.
       * @example Lunch club
       */
      circle_name?: string | null;
      /**
       * @description Who issued the link; `null` once expired, or if they no longer have an account.
       * @example Camille
       */
      inviter_display_name?: string | null;
      /** @description Whether it can be used. */
      status: components['schemas']['InviteStatus'];
    };
    /**
     * @description Whether an invite link can still be used.
     * @enum {string}
     */
    InviteStatus: 'valid' | 'expired';
    /** @description Someone asking to join, as the circle's admins see them. */
    JoinRequest: {
      /**
       * Format: date-time
       * @description When it was made.
       */
      created_at: string;
      /**
       * Format: date-time
       * @description When an admin decided, if one did.
       */
      decided_at?: string | null;
      /**
       * @description The name the requester gave.
       * @example Hugo
       */
      display_name: string;
      /**
       * @description The requester's email address, verified by a magic link.
       * @example hugo@example.test
       */
      email: string;
      /**
       * Format: date-time
       * @description When the requester verified their email.
       */
      email_verified_at: string;
      /**
       * Format: uuid
       * @description Its id.
       */
      id: string;
      /** @description Where it stands. */
      status: components['schemas']['JoinRequestStatus'];
    };
    /** @description Asking to join a circle through its invite link. */
    JoinRequestCreate: {
      /**
       * @description The name the circle's admins (and later its members) will see.
       * @example Hugo
       */
      display_name: string;
      /**
       * @description The requester's email: a magic link is sent there to verify it.
       * @example hugo@example.test
       */
      email: string;
      /** @description Language of the emails, and of the account if one is created. */
      locale: components['schemas']['Locale'];
      /**
       * @description The invite link's token.
       * @example xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
       */
      token: string;
    };
    /**
     * @description Join requests waiting for a decision. Only requests whose email is verified are
     *     shown: an unverified request proves nothing about who made it.
     */
    JoinRequestList: {
      /** @description Oldest first. */
      join_requests: components['schemas']['JoinRequest'][];
    };
    /**
     * @description Where a join request stands.
     * @enum {string}
     */
    JoinRequestStatus: 'pending' | 'approved' | 'rejected';
    /**
     * @description A supported locale. Stored as text (`users.locale`, `join_requests.locale`), where a
     *     `CHECK` constraint mirrors this list.
     * @enum {string}
     */
    Locale: 'fr' | 'en';
    /** @description Asks for a sign-in link by email. */
    MagicLinkRequest: {
      /**
       * @description The account's email address.
       * @example camille@example.test
       */
      email: string;
      /** @description Language of the email. */
      locale: components['schemas']['Locale'];
    };
    /** @description The signed-in user. */
    Me: {
      /**
       * Format: date-time
       * @description Their last full second factor (sign-in or step-up). Sensitive actions need it to be
       *     less than 10 minutes old.
       */
      authenticated_at: string;
      /**
       * @description The name their circles see.
       * @example Camille
       */
      display_name: string;
      /**
       * @description Their email address.
       * @example camille@example.test
       */
      email: string;
      /**
       * Format: uuid
       * @description Their id.
       */
      id: string;
      /** @description Their language. */
      locale: components['schemas']['Locale'];
    };
    /** @description A member of a circle, as the other members see them. */
    Member: {
      /**
       * @description Their display name.
       * @example Hugo
       */
      display_name: string;
      /**
       * Format: date-time
       * @description When they joined.
       */
      joined_at: string;
      /** @description Their role. */
      role: components['schemas']['CircleRole'];
      /**
       * Format: uuid
       * @description Their account id.
       */
      user_id: string;
    };
    /** @description A circle's members. */
    MemberList: {
      /** @description Admins first, then by name. */
      members: components['schemas']['Member'][];
    };
    /**
     * @description What the browser must do next to finish signing in.
     * @enum {string}
     */
    NextStep: 'totp' | 'passkey' | 'enroll';
    /** @description A registered passkey. */
    Passkey: {
      /**
       * Format: date-time
       * @description When it was registered.
       */
      created_at: string;
      /**
       * Format: uuid
       * @description Its id.
       */
      id: string;
      /** @description The user's label. */
      name: string;
    };
    /** @description The browser's answer to a passkey sign-in ceremony. */
    PasskeyLogin: {
      /**
       * Format: uuid
       * @description From [`WebauthnChallenge`].
       */
      challenge_id: string;
      /** @description The `PublicKeyCredential`, in the WebAuthn JSON format. */
      credential: {
        [key: string]: unknown;
      };
    };
    /** @description The browser's answer to a passkey registration ceremony. */
    PasskeyRegistration: {
      /**
       * Format: uuid
       * @description From [`WebauthnChallenge`].
       */
      challenge_id: string;
      /** @description The `PublicKeyCredential`, in the WebAuthn JSON format. */
      credential: {
        [key: string]: unknown;
      };
      /**
       * @description The user's label for the passkey.
       * @example iPhone
       */
      name: string;
    };
    /** @description Readiness payload. */
    Readiness: {
      /**
       * @description `ok` or `unreachable`.
       * @example ok
       */
      database: string;
      /** @description Whether the schema matches this build. Ready only when `current`. */
      schema?: components['schemas']['SchemaState'];
      /**
       * @description `ready` when the api can serve traffic, `unavailable` otherwise.
       * @example ready
       */
      status: string;
    };
    /** @description One of the account's single-use recovery codes. */
    RecoveryCode: {
      /**
       * @description The code, with or without its dashes.
       * @example 7KQ2-M9XD-4TPA
       */
      code: string;
    };
    /** @description A fresh set of recovery codes, shown this once. The previous set stops working. */
    RecoveryCodes: {
      /** @description Ten single-use codes. */
      codes: string[];
    };
    /** @description How many sessions were ended. */
    RevokedSessions: {
      /**
       * Format: int64
       * @description Sessions deleted, the current one excluded.
       * @example 2
       */
      revoked: number;
    };
    /**
     * @description Whether the database schema matches the migrations compiled into this binary.
     * @enum {string}
     */
    SchemaState: 'current' | 'behind' | 'ahead' | 'unknown';
    /** @description The signed-in user's active sessions, most recently used first. */
    SessionList: {
      /** @description The sessions. */
      sessions: components['schemas']['SessionSummary'][];
    };
    /** @description One signed-in browser or device. */
    SessionSummary: {
      /**
       * Format: date-time
       * @description When it signed in.
       */
      created_at: string;
      /** @description True for the session making this request. */
      current: boolean;
      /**
       * Format: date-time
       * @description When it ends at the latest (30 days after sign-in; 7 days without use end it sooner).
       */
      expires_at: string;
      /**
       * Format: uuid
       * @description Its id, for `DELETE /api/sessions/{id}`.
       */
      id: string;
      /**
       * Format: date-time
       * @description When it was last used (refreshed at most once a minute).
       */
      last_seen_at: string;
      /** @description The browser's `User-Agent` when it signed in, to recognise the device. */
      user_agent?: string | null;
    };
    /** @description The outcome of a first step; the session cookie set with it allows the next one. */
    SignInStep: {
      /** @description The next step. */
      next: components['schemas']['NextStep'];
    };
    /**
     * @description A one-time token from a link (magic link, enrollment link): the 43-character
     *     `token` parameter of its URL.
     */
    TokenRequest: {
      /**
       * @description The token, as found in the link.
       * @example xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
       */
      token: string;
    };
    /** @description A 6-digit code from an authenticator app. */
    TotpCode: {
      /**
       * @description The code.
       * @example 492039
       */
      code: string;
    };
    /** @description A new authenticator-app secret, to be confirmed with a first code. */
    TotpEnrollment: {
      /** @description The `otpauth://totp/…` URI, for the QR code. */
      otpauth_uri: string;
      /**
       * @description The shared secret in base32, for typing it in by hand.
       * @example JBSWY3DPEHPK3PXP
       */
      secret: string;
    };
    /** @description The first half of a WebAuthn ceremony. */
    WebauthnChallenge: {
      /**
       * Format: uuid
       * @description Identifies the ceremony; send it back with the browser's answer.
       */
      challenge_id: string;
      /**
       * @description The options for `navigator.credentials.get()` (sign-in) or `.create()`
       *     (registration), in the WebAuthn JSON format.
       */
      options: {
        [key: string]: unknown;
      };
    };
  };
  responses: never;
  parameters: never;
  requestBodies: never;
  headers: never;
  pathItems: never;
}
export type $defs = Record<string, never>;
export interface operations {
  enroll: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody: {
      content: {
        'application/json': components['schemas']['TokenRequest'];
      };
    };
    responses: {
      /** @description Link accepted; `Set-Cookie` carries the enrollment session */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['SignInStep'];
        };
      };
      /** @description `invalid_token`: unknown, expired, revoked or used link; `invalid_request` */
      400: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `rate_limited` */
      429: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  logout: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description Signed out; `Set-Cookie` deletes the session cookie */
      204: {
        headers: {
          [name: string]: unknown;
        };
        content?: never;
      };
      /** @description `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  request_magic_link: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody: {
      content: {
        'application/json': components['schemas']['MagicLinkRequest'];
      };
    };
    responses: {
      /** @description Accepted. If the email has an account, a link valid 15 minutes is on its way. */
      202: {
        headers: {
          [name: string]: unknown;
        };
        content?: never;
      };
      /** @description `invalid_request`: malformed body */
      400: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `bad_origin`: the `Origin` header is not the app's own */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `rate_limited` */
      429: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  verify_magic_link: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody: {
      content: {
        'application/json': components['schemas']['TokenRequest'];
      };
    };
    responses: {
      /** @description Link accepted; `Set-Cookie` carries the next step's session */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['SignInStep'];
        };
      };
      /** @description `invalid_token`: unknown, expired or used link; `invalid_request`: malformed body */
      400: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `rate_limited` */
      429: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  passkey_login_options: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description Options for `navigator.credentials.get()` */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['WebauthnChallenge'];
        };
      };
      /** @description `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `rate_limited` */
      429: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  passkey_login_verify: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody: {
      content: {
        'application/json': components['schemas']['PasskeyLogin'];
      };
    };
    responses: {
      /** @description Signed in; `Set-Cookie` carries the active session */
      204: {
        headers: {
          [name: string]: unknown;
        };
        content?: never;
      };
      /** @description `invalid_credential`: unknown ceremony or failed verification; `invalid_request` */
      400: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `rate_limited` */
      429: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  passkey_register_options: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description Options for `navigator.credentials.create()` */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['WebauthnChallenge'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `reauthentication_required`: re-authenticate first; `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  passkey_register_verify: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody: {
      content: {
        'application/json': components['schemas']['PasskeyRegistration'];
      };
    };
    responses: {
      /** @description Registered (during enrollment, `Set-Cookie` carries the new active session) */
      201: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['Passkey'];
        };
      };
      /** @description `invalid_credential`; `invalid_request` */
      400: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `reauthentication_required`; `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  regenerate_recovery_codes: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description The new codes; store them offline */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['RecoveryCodes'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `reauthentication_required`; `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  verify_recovery_code: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody: {
      content: {
        'application/json': components['schemas']['RecoveryCode'];
      };
    };
    responses: {
      /** @description Signed in; `Set-Cookie` carries the active session */
      204: {
        headers: {
          [name: string]: unknown;
        };
        content?: never;
      };
      /** @description `invalid_code`; `invalid_request` */
      400: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `unauthenticated`: no `second_factor` session */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `rate_limited` */
      429: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  confirm_totp: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody: {
      content: {
        'application/json': components['schemas']['TotpCode'];
      };
    };
    responses: {
      /** @description Confirmed (during enrollment, `Set-Cookie` carries the new active session) */
      204: {
        headers: {
          [name: string]: unknown;
        };
        content?: never;
      };
      /** @description `invalid_code`; `invalid_request` */
      400: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `reauthentication_required`; `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `conflict`: no authenticator app waiting for confirmation */
      409: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  enroll_totp: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description The secret to scan; confirm it with a first code */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['TotpEnrollment'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `reauthentication_required`; `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  verify_totp: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody: {
      content: {
        'application/json': components['schemas']['TotpCode'];
      };
    };
    responses: {
      /** @description Signed in or re-authenticated; `Set-Cookie` carries the new active session */
      204: {
        headers: {
          [name: string]: unknown;
        };
        content?: never;
      };
      /** @description `invalid_code`: wrong or reused code; `invalid_request` */
      400: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `unauthenticated`: no `second_factor` or active session */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `rate_limited`: too many wrong codes */
      429: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  list_circles: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description The caller's circles */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['CircleList'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  create_circle: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody: {
      content: {
        'application/json': components['schemas']['CircleCreate'];
      };
    };
    responses: {
      /** @description Created */
      201: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['Circle'];
        };
      };
      /** @description `invalid_request`: missing or invalid name */
      400: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  get_circle: {
    parameters: {
      query?: never;
      header?: never;
      path: {
        /** @description The circle */
        id: string;
      };
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description The circle */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['Circle'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `not_found`: no such circle, or the caller is not a member */
      404: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  list_invites: {
    parameters: {
      query?: never;
      header?: never;
      path: {
        /** @description The circle */
        id: string;
      };
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description The live invite link, if any */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['InviteList'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `forbidden`: not an admin of the circle */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `not_found`: no such circle, or the caller is not a member */
      404: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  create_invite: {
    parameters: {
      query?: never;
      header?: never;
      path: {
        /** @description The circle */
        id: string;
      };
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description The new link, shown this once */
      201: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['InviteCreated'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `forbidden`: not an admin of the circle; `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `not_found`: no such circle, or the caller is not a member */
      404: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  revoke_invite: {
    parameters: {
      query?: never;
      header?: never;
      path: {
        /** @description The circle */
        id: string;
        /** @description The invite link */
        invite_id: string;
      };
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description Revoked */
      204: {
        headers: {
          [name: string]: unknown;
        };
        content?: never;
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `forbidden`: not an admin of the circle; `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `not_found`: no such circle or live link, or the caller is not a member */
      404: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  list_join_requests: {
    parameters: {
      query?: never;
      header?: never;
      path: {
        /** @description The circle */
        id: string;
      };
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description Pending, verified requests */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['JoinRequestList'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `forbidden`: not an admin of the circle */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `not_found`: no such circle, or the caller is not a member */
      404: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  approve_join_request: {
    parameters: {
      query?: never;
      header?: never;
      path: {
        /** @description The circle */
        id: string;
        /** @description The join request */
        request_id: string;
      };
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description Approved */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['JoinRequest'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `forbidden`: not an admin of the circle; `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `not_found`: no such circle or verified request, or the caller is not a member */
      404: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `conflict`: already decided */
      409: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  reject_join_request: {
    parameters: {
      query?: never;
      header?: never;
      path: {
        /** @description The circle */
        id: string;
        /** @description The join request */
        request_id: string;
      };
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description Rejected */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['JoinRequest'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `forbidden`: not an admin of the circle; `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `not_found`: no such circle or verified request, or the caller is not a member */
      404: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `conflict`: already decided */
      409: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  list_members: {
    parameters: {
      query?: never;
      header?: never;
      path: {
        /** @description The circle */
        id: string;
      };
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description The members */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['MemberList'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `not_found`: no such circle, or the caller is not a member */
      404: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  remove_member: {
    parameters: {
      query?: never;
      header?: never;
      path: {
        /** @description The circle */
        id: string;
        /** @description The member to remove; the caller's own id to leave */
        user_id: string;
      };
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description Removed */
      204: {
        headers: {
          [name: string]: unknown;
        };
        content?: never;
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `forbidden`: a plain member removing someone else; `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `not_found`: no such circle or member, or the caller is not a member */
      404: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `last_admin`: the circle would be left without an admin */
      409: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  live: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description The api process is up */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['Health'];
        };
      };
    };
  };
  ready: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description Postgres is reachable and the schema is current */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['Readiness'];
        };
      };
      /** @description Postgres is unreachable, or the schema doesn't match this build */
      503: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['Readiness'];
        };
      };
    };
  };
  request_to_join: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody: {
      content: {
        'application/json': components['schemas']['JoinRequestCreate'];
      };
    };
    responses: {
      /** @description Accepted: check your email */
      202: {
        headers: {
          [name: string]: unknown;
        };
        content?: never;
      };
      /** @description `invalid_request` */
      400: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `rate_limited` */
      429: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  preview_invite: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody: {
      content: {
        'application/json': components['schemas']['TokenRequest'];
      };
    };
    responses: {
      /** @description The preview */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['InvitePreview'];
        };
      };
      /** @description `invalid_request` */
      400: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `not_found`: unknown or revoked link */
      404: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `rate_limited` */
      429: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  me: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description The signed-in user */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['Me'];
        };
      };
      /** @description `unauthenticated`: no active session */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  list_sessions: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description Active sessions, most recently used first */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['SessionList'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  revoke_session: {
    parameters: {
      query?: never;
      header?: never;
      path: {
        /** @description The session to end */
        id: string;
      };
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description Ended */
      204: {
        headers: {
          [name: string]: unknown;
        };
        content?: never;
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `not_found`: no such session of this user */
      404: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
  revoke_other_sessions: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description The other sessions are ended */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['RevokedSessions'];
        };
      };
      /** @description `unauthenticated` */
      401: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
      /** @description `bad_origin` */
      403: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['ErrorBody'];
        };
      };
    };
  };
}
