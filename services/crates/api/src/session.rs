//! Server-side sessions and the extractors that guard every route (ADR-0024).
//!
//! # The cookie
//!
//! `__Host-pfl_session=<token>; Path=/; Max-Age=…; HttpOnly; Secure; SameSite=Strict`.
//! The token is 256 random bits, base64url without padding (43 characters). Only its
//! SHA-256 is stored (`sessions.token_hash`). The `__Host-` prefix makes browsers refuse
//! the cookie unless it is `Secure`, has `Path=/` and no `Domain`, so no other host can
//! set or overwrite it.
//!
//! # Lifetimes
//!
//! | Stage | Lifetime | Then |
//! |---|---|---|
//! | `second_factor` (after a magic link) | [`SECOND_FACTOR_LIFETIME`] | a TOTP or recovery code issues an `active` session |
//! | `enrollment` (new account) | [`ENROLLMENT_LIFETIME`] | the first passkey or TOTP issues an `active` session |
//! | `active` | [`ABSOLUTE_LIFETIME`], or [`IDLE_TIMEOUT`] without use | sign in again |
//!
//! Every step up creates a new session (new token) and deletes the old one: a session
//! never changes stage, so a token known before sign-in is worthless after it.
//!
//! # Extractors
//!
//! A handler states its policy by the extractor it takes, before any other argument:
//!
//! | Extractor | Accepts | Otherwise |
//! |---|---|---|
//! | [`CurrentUser`] | an `active` session | `401 unauthenticated` |
//! | [`RecentAuth`] | an `active` session re-authenticated within [`RECENT_AUTH_WINDOW`] | `401`, or `403 reauthentication_required` |
//! | [`SecondFactorSession`] | a `second_factor` session | `401` |
//! | [`SignInOrStepUp`] | a `second_factor` or an `active` session | `401` |
//! | [`EnrollmentOrRecentAuth`] | an `enrollment` session, or what [`RecentAuth`] accepts | `401`, or `403 reauthentication_required` |
//!
//! A route with none of them is public. The session is looked up once per request
//! (through `auth_resolve_session`) and cached in the request's extensions.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::FromRequestParts;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use cookie::{Cookie, SameSite};
use http::header::{COOKIE, USER_AGENT};
use http::request::Parts;
use http::{HeaderMap, HeaderValue};
use pfl_db::UserId;
use sha2::{Digest as _, Sha256};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::error::{ApiError, ErrorCode};

/// Name of the session cookie.
pub const SESSION_COOKIE: &str = "__Host-pfl_session";
/// An active session ends this long after sign-in, whatever happens.
pub const ABSOLUTE_LIFETIME: Duration = Duration::from_hours(30 * 24);
/// An active session ends after this long without a request. Enforced in SQL, by
/// `auth_resolve_session`.
pub const IDLE_TIMEOUT: Duration = Duration::from_hours(7 * 24);
/// Sensitive actions need a re-authentication at most this old.
pub const RECENT_AUTH_WINDOW: Duration = Duration::from_mins(10);
/// A session waiting for its second factor.
pub const SECOND_FACTOR_LIFETIME: Duration = Duration::from_mins(10);
/// A session enrolling a new account's first factors.
pub const ENROLLMENT_LIFETIME: Duration = Duration::from_mins(30);
/// Longest `User-Agent` kept for the list of sessions, in characters.
pub const MAX_USER_AGENT_CHARS: usize = 256;

/// Where a session stands in the sign-in flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStage {
    /// The magic link was used; a TOTP or recovery code must follow.
    SecondFactor,
    /// A new account registers its first passkey or authenticator app.
    Enrollment,
    /// Fully signed in.
    Active,
}

impl SessionStage {
    /// The value stored in `sessions.stage`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SecondFactor => "second_factor",
            Self::Enrollment => "enrollment",
            Self::Active => "active",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        [Self::SecondFactor, Self::Enrollment, Self::Active]
            .into_iter()
            .find(|stage| stage.as_str() == value)
    }

    /// How long a new session of this stage lives.
    pub const fn lifetime(self) -> Duration {
        match self {
            Self::SecondFactor => SECOND_FACTOR_LIFETIME,
            Self::Enrollment => ENROLLMENT_LIFETIME,
            Self::Active => ABSOLUTE_LIFETIME,
        }
    }
}

/// A one-time secret (session cookie, magic link, enrollment or invite link): 256 random
/// bits, shown once as base64url, stored only as its SHA-256.
#[derive(Clone)]
pub struct Token {
    encoded: String,
    hash: [u8; 32],
}

impl Token {
    /// A fresh random token.
    pub fn generate() -> Self {
        let bytes = pfl_crypto::random_token();
        Self {
            encoded: URL_SAFE_NO_PAD.encode(bytes),
            hash: Sha256::digest(bytes).into(),
        }
    }

    /// Reads a token presented by a client. `None` unless it is exactly 43 base64url
    /// characters (32 bytes): anything else can't be one of ours.
    pub fn parse(encoded: &str) -> Option<Self> {
        if encoded.len() != 43 {
            return None;
        }
        let bytes: [u8; 32] = URL_SAFE_NO_PAD.decode(encoded).ok()?.try_into().ok()?;
        Some(Self {
            encoded: encoded.to_owned(),
            hash: Sha256::digest(bytes).into(),
        })
    }

    /// The value to give the client (cookie value, link parameter).
    pub fn expose(&self) -> &str {
        &self.encoded
    }

    /// The SHA-256 to store and look up.
    pub fn hash(&self) -> &[u8; 32] {
        &self.hash
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token([REDACTED])")
    }
}

/// `Set-Cookie` value carrying a session token for `lifetime`.
pub fn session_cookie(token: &Token, lifetime: Duration) -> HeaderValue {
    let max_age = i64::try_from(lifetime.as_secs()).unwrap_or(i64::MAX);
    cookie_header(token.expose(), max_age)
}

/// `Set-Cookie` value deleting the session cookie.
pub fn clear_session_cookie() -> HeaderValue {
    cookie_header("", 0)
}

fn cookie_header(value: &str, max_age_seconds: i64) -> HeaderValue {
    let cookie = Cookie::build((SESSION_COOKIE, value))
        .path("/")
        .max_age(time::Duration::seconds(max_age_seconds))
        .http_only(true)
        .secure(true)
        .same_site(SameSite::Strict)
        .build();
    // Built from a fixed name and base64url (or empty): always a valid header value.
    HeaderValue::from_str(&cookie.to_string()).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// The session token from the request's `Cookie` headers. `None` when absent, malformed,
/// or sent twice with different values.
pub fn token_from_headers(headers: &HeaderMap) -> Option<Token> {
    let mut found: Option<String> = None;
    for header in headers.get_all(COOKIE) {
        let Ok(text) = header.to_str() else { continue };
        for cookie in Cookie::split_parse(text).flatten() {
            if cookie.name() != SESSION_COOKIE {
                continue;
            }
            match &found {
                Some(previous) if previous != cookie.value() => return None,
                _ => found = Some(cookie.value().to_owned()),
            }
        }
    }
    Token::parse(&found?)
}

/// A valid session, as found behind a request's cookie.
#[derive(Debug, Clone)]
pub struct Session {
    /// `sessions.id`.
    pub id: Uuid,
    /// Its account.
    pub user_id: UserId,
    /// Its stage.
    pub stage: SessionStage,
    /// The last full second factor (sign-in or step-up); `None` before the first.
    pub authenticated_at: Option<OffsetDateTime>,
    /// Its absolute expiry.
    pub expires_at: OffsetDateTime,
}

impl Session {
    /// True when the last re-authentication is within [`RECENT_AUTH_WINDOW`].
    pub fn recently_authenticated(&self, now: OffsetDateTime) -> bool {
        recently(self.authenticated_at, now)
    }
}

/// True when `authenticated_at` is within [`RECENT_AUTH_WINDOW`] before `now` (a minute
/// of clock skew between the api and the database is tolerated).
fn recently(authenticated_at: Option<OffsetDateTime>, now: OffsetDateTime) -> bool {
    authenticated_at
        .is_some_and(|at| now - at <= RECENT_AUTH_WINDOW && at <= now + Duration::from_mins(1))
}

/// Looks up the session behind `token` (any stage), refreshing its idle timer.
pub async fn resolve(db: &PgPool, token: &Token) -> Result<Option<Session>, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT session_id AS "session_id!", user_id AS "user_id!", stage AS "stage!",
               authenticated_at, expires_at AS "expires_at!"
        FROM auth_resolve_session($1)
        "#,
        token.hash().as_slice(),
    )
    .fetch_optional(db)
    .await?;
    Ok(row.and_then(|row| {
        Some(Session {
            id: row.session_id,
            user_id: UserId::new(row.user_id),
            stage: SessionStage::parse(&row.stage)?,
            authenticated_at: row.authenticated_at,
            expires_at: row.expires_at,
        })
    }))
}

/// A session just created, and the cookie that carries it.
#[derive(Debug, Clone)]
pub struct NewSession {
    /// `sessions.id`.
    pub id: Uuid,
    /// The `Set-Cookie` header value to send.
    pub set_cookie: HeaderValue,
}

/// Creates a session for `user` at `stage`. Must run in a transaction acting for `user`
/// (`pfl_db::rls::with_user`). An `active` session counts as a fresh authentication.
///
/// When a session steps up, call this for the new stage and delete the old session in
/// the same transaction.
pub async fn create(
    conn: &mut PgConnection,
    user: UserId,
    stage: SessionStage,
    user_agent: Option<&str>,
) -> Result<NewSession, sqlx::Error> {
    let token = Token::generate();
    let lifetime = stage.lifetime();
    let user_agent = user_agent.map(|ua| ua.chars().take(MAX_USER_AGENT_CHARS).collect::<String>());
    let id = sqlx::query_scalar!(
        r#"
        INSERT INTO sessions (user_id, token_hash, stage, expires_at, authenticated_at, user_agent)
        VALUES ($1, $2, $3, now() + $4 * interval '1 second',
                CASE WHEN $3 = 'active' THEN now() END, $5)
        RETURNING id
        "#,
        user.as_uuid(),
        token.hash().as_slice(),
        stage.as_str(),
        f64::from(u32::try_from(lifetime.as_secs()).unwrap_or(u32::MAX)),
        user_agent,
    )
    .fetch_one(conn)
    .await?;
    Ok(NewSession {
        id,
        set_cookie: session_cookie(&token, lifetime),
    })
}

/// The request's `User-Agent`, for [`create`].
pub fn user_agent(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(USER_AGENT)
        .and_then(|value| value.to_str().ok())
}

/// What the request's cookie resolved to, cached in its extensions.
#[derive(Debug, Clone)]
struct Resolved {
    /// A session cookie was sent (valid or not).
    presented: bool,
    session: Option<Session>,
}

async fn resolved(parts: &mut Parts, state: &AppState) -> Result<Arc<Resolved>, ApiError> {
    if let Some(cached) = parts.extensions.get::<Arc<Resolved>>() {
        return Ok(Arc::clone(cached));
    }
    let presented = parts.headers.get_all(COOKIE).iter().any(|value| {
        value
            .to_str()
            .is_ok_and(|text| text.contains(SESSION_COOKIE))
    });
    let session = match token_from_headers(&parts.headers) {
        Some(token) => resolve(&state.db, &token).await?,
        None => None,
    };
    let resolved = Arc::new(Resolved { presented, session });
    parts.extensions.insert(Arc::clone(&resolved));
    Ok(resolved)
}

/// `401 unauthenticated`, deleting the cookie when it points to no live session (so the
/// browser stops sending a dead one), but never a live session of another stage.
fn unauthenticated(resolved: &Resolved) -> ApiError {
    let error = ApiError::new(ErrorCode::Unauthenticated);
    if resolved.presented && resolved.session.is_none() {
        error.with_cookie(clear_session_cookie())
    } else {
        error
    }
}

/// The session behind the request, any stage, if valid. For public routes that behave
/// differently for a signed-in caller (logout, passkey step-up).
#[derive(Debug, Clone)]
pub struct MaybeSession(pub Option<Session>);

impl FromRequestParts<AppState> for MaybeSession {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        Ok(Self(resolved(parts, state).await?.session.clone()))
    }
}

/// A fully signed-in caller (an `active` session).
#[derive(Debug, Clone)]
pub struct CurrentUser {
    /// Who is asking.
    pub user_id: UserId,
    /// The session they use.
    pub session_id: Uuid,
    /// Their last full second factor.
    pub authenticated_at: OffsetDateTime,
}

impl CurrentUser {
    fn from_session(session: &Session) -> Option<Self> {
        (session.stage == SessionStage::Active).then_some(())?;
        Some(Self {
            user_id: session.user_id,
            session_id: session.id,
            authenticated_at: session.authenticated_at?,
        })
    }
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let resolved = resolved(parts, state).await?;
        resolved
            .session
            .as_ref()
            .and_then(Self::from_session)
            .ok_or_else(|| unauthenticated(&resolved))
    }
}

/// A signed-in caller who re-authenticated within [`RECENT_AUTH_WINDOW`]: required for
/// actions that would let a thief keep access (ADR-0024).
#[derive(Debug, Clone)]
pub struct RecentAuth(pub CurrentUser);

impl FromRequestParts<AppState> for RecentAuth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let user = CurrentUser::from_request_parts(parts, state).await?;
        if recently(Some(user.authenticated_at), OffsetDateTime::now_utc()) {
            Ok(Self(user))
        } else {
            Err(ErrorCode::ReauthenticationRequired.into())
        }
    }
}

/// A caller halfway through signing in: the magic link was used, a TOTP or recovery
/// code must follow.
#[derive(Debug, Clone)]
pub struct SecondFactorSession(pub Session);

impl FromRequestParts<AppState> for SecondFactorSession {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let resolved = resolved(parts, state).await?;
        match &resolved.session {
            Some(session) if session.stage == SessionStage::SecondFactor => {
                Ok(Self(session.clone()))
            }
            _ => Err(unauthenticated(&resolved)),
        }
    }
}

/// A caller finishing a sign-in (`second_factor`), or a signed-in caller stepping up
/// (`active`): the TOTP check serves both.
#[derive(Debug, Clone)]
pub struct SignInOrStepUp(pub Session);

impl FromRequestParts<AppState> for SignInOrStepUp {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let resolved = resolved(parts, state).await?;
        match &resolved.session {
            Some(session)
                if matches!(
                    session.stage,
                    SessionStage::SecondFactor | SessionStage::Active
                ) =>
            {
                Ok(Self(session.clone()))
            }
            _ => Err(unauthenticated(&resolved)),
        }
    }
}

/// A new account registering its first factors (`enrollment`), or a signed-in caller
/// who re-authenticated recently, adding one more.
#[derive(Debug, Clone)]
pub struct EnrollmentOrRecentAuth(pub Session);

impl FromRequestParts<AppState> for EnrollmentOrRecentAuth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let resolved = resolved(parts, state).await?;
        match &resolved.session {
            Some(session) if session.stage == SessionStage::Enrollment => Ok(Self(session.clone())),
            Some(session) if session.stage == SessionStage::Active => {
                if session.recently_authenticated(OffsetDateTime::now_utc()) {
                    Ok(Self(session.clone()))
                } else {
                    Err(ErrorCode::ReauthenticationRequired.into())
                }
            }
            _ => Err(unauthenticated(&resolved)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_43_base64url_characters_and_hash_to_32_bytes() {
        let token = Token::generate();
        assert_eq!(token.expose().len(), 43);
        assert!(
            token
                .expose()
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
        let parsed = Token::parse(token.expose()).unwrap();
        assert_eq!(parsed.hash(), token.hash());
        assert_ne!(Token::generate().hash(), token.hash());
    }

    #[test]
    fn a_known_token_hashes_to_its_sha256() {
        // 32 zero bytes, base64url: "AAAA…A" (43 characters).
        let token = Token::parse(&"A".repeat(43)).unwrap();
        assert_eq!(
            token.hash().iter().fold(String::new(), |mut hex, byte| {
                use std::fmt::Write as _;
                let _ = write!(hex, "{byte:02x}");
                hex
            }),
            "66687aadf862bd776c8fc18b8e9f8e20089714856ee233b3902a591d0d5f2925"
        );
    }

    #[test]
    fn anything_but_a_well_formed_token_is_refused() {
        for bad in [
            "",
            "short",
            &"A".repeat(42),
            &"A".repeat(44),
            &format!("{}=", "A".repeat(42)),
            &format!("{}+", "A".repeat(42)),
        ] {
            assert!(Token::parse(bad).is_none(), "{bad:?}");
        }
        assert_eq!(
            format!("{:?}", Token::parse(&"A".repeat(43)).unwrap()),
            "Token([REDACTED])"
        );
    }

    #[test]
    fn the_session_cookie_has_every_protective_attribute() {
        let token = Token::parse(&"A".repeat(43)).unwrap();
        assert_eq!(
            session_cookie(&token, ABSOLUTE_LIFETIME),
            format!(
                "__Host-pfl_session={}; HttpOnly; SameSite=Strict; Secure; Path=/; Max-Age=2592000",
                "A".repeat(43)
            )
            .as_str()
        );
        assert_eq!(
            clear_session_cookie(),
            "__Host-pfl_session=; HttpOnly; SameSite=Strict; Secure; Path=/; Max-Age=0"
        );
    }

    #[test]
    fn the_token_is_read_from_any_cookie_header_but_never_ambiguously() {
        let token = Token::generate();
        let token = token.expose();
        let mut headers = HeaderMap::new();
        headers.append(COOKIE, HeaderValue::from_static("theme=dark"));
        headers.append(
            COOKIE,
            HeaderValue::from_str(&format!("a=1; {SESSION_COOKIE}={token}")).unwrap(),
        );
        assert_eq!(token_from_headers(&headers).unwrap().expose(), token);
        // The same value twice (some proxies duplicate headers) is still one token.
        headers.append(
            COOKIE,
            HeaderValue::from_str(&format!("{SESSION_COOKIE}={token}")).unwrap(),
        );
        assert!(token_from_headers(&headers).is_some());

        let other = Token::generate();
        headers.append(
            COOKIE,
            HeaderValue::from_str(&format!("{SESSION_COOKIE}={}", other.expose())).unwrap(),
        );
        assert!(
            token_from_headers(&headers).is_none(),
            "two different values"
        );
        assert!(token_from_headers(&HeaderMap::new()).is_none());
    }

    #[test]
    fn lifetimes_match_the_policy() {
        assert_eq!(ABSOLUTE_LIFETIME.as_secs(), 30 * 24 * 3600);
        assert_eq!(IDLE_TIMEOUT.as_secs(), 7 * 24 * 3600);
        assert_eq!(RECENT_AUTH_WINDOW.as_secs(), 600);
        assert_eq!(SessionStage::SecondFactor.lifetime().as_secs(), 600);
        assert_eq!(SessionStage::Enrollment.lifetime().as_secs(), 1800);
    }

    #[test]
    fn recent_means_within_ten_minutes() {
        let now = OffsetDateTime::now_utc();
        let at = |ago: Duration| Session {
            id: Uuid::nil(),
            user_id: UserId::new(Uuid::nil()),
            stage: SessionStage::Active,
            authenticated_at: Some(now - ago),
            expires_at: now,
        };
        assert!(at(Duration::from_mins(9)).recently_authenticated(now));
        assert!(!at(Duration::from_mins(11)).recently_authenticated(now));
        let never = Session {
            authenticated_at: None,
            ..at(Duration::ZERO)
        };
        assert!(!never.recently_authenticated(now));
    }
}
