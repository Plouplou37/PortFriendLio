//! Sign-in, enrollment and second factors (ADR-0006, ADR-0023, ADR-0024).
//!
//! Every sign-in is two factors: a passkey alone, or a magic link followed by a TOTP code
//! (or a recovery code). There is no sign-up: accounts come from circle invitations and
//! from `api admin create-founder`, and a new account registers its factors through an
//! `enrollment` session.
//!
//! Each step that succeeds answers with a new session cookie (`Set-Cookie:
//! __Host-pfl_session=…`) and deletes the previous session: a session never changes stage.
//!
//! Only `logout` is implemented so far; the other routes are the contract.

use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::response::IntoResponse;
use pfl_db::Locale;
use pfl_db::rls::with_user;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::AppState;
use crate::error::{ApiError, ApiJson, ErrorBody};
use crate::session::{
    EnrollmentOrRecentAuth, MaybeSession, RecentAuth, SecondFactorSession, SignInOrStepUp,
    clear_session_cookie,
};

pub(crate) fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(request_magic_link))
        .routes(routes!(verify_magic_link))
        .routes(routes!(verify_totp))
        .routes(routes!(verify_recovery_code))
        .routes(routes!(passkey_login_options))
        .routes(routes!(passkey_login_verify))
        .routes(routes!(passkey_register_options))
        .routes(routes!(passkey_register_verify))
        .routes(routes!(enroll_totp))
        .routes(routes!(confirm_totp))
        .routes(routes!(regenerate_recovery_codes))
        .routes(routes!(enroll))
        .routes(routes!(logout))
}

// ── Types ───────────────────────────────────────────────────────────────────

/// Asks for a sign-in link by email.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MagicLinkRequest {
    /// The account's email address.
    #[schema(min_length = 3, max_length = 254, example = "camille@example.test")]
    pub email: String,
    /// Language of the email.
    pub locale: Locale,
}

/// A one-time token from a link (magic link, enrollment link): the 43-character
/// `token` parameter of its URL.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenRequest {
    /// The token, as found in the link.
    #[schema(
        min_length = 43,
        max_length = 43,
        example = "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
    )]
    pub token: String,
}

/// What the browser must do next to finish signing in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NextStep {
    /// Enter a code from the authenticator app (`POST /api/auth/totp/verify`), or a
    /// recovery code (`POST /api/auth/recovery/verify`).
    Totp,
    /// The account has no authenticator app: sign in with a passkey instead
    /// (`POST /api/auth/passkey/login/options`).
    Passkey,
    /// A new account: register a passkey or an authenticator app
    /// (`/api/auth/passkey/register/*`, `/api/auth/totp/enroll`).
    Enroll,
}

/// The outcome of a first step; the session cookie set with it allows the next one.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SignInStep {
    /// The next step.
    pub next: NextStep,
}

/// A 6-digit code from an authenticator app.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TotpCode {
    /// The code.
    #[schema(pattern = "^[0-9]{6}$", example = "492039")]
    pub code: String,
}

/// One of the account's single-use recovery codes.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoveryCode {
    /// The code, with or without its dashes.
    #[schema(min_length = 1, max_length = 64, example = "7KQ2-M9XD-4TPA")]
    pub code: String,
}

/// The first half of a WebAuthn ceremony.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WebauthnChallenge {
    /// Identifies the ceremony; send it back with the browser's answer.
    pub challenge_id: Uuid,
    /// The options for `navigator.credentials.get()` (sign-in) or `.create()`
    /// (registration), in the WebAuthn JSON format.
    #[schema(value_type = std::collections::HashMap<String, serde_json::Value>)]
    pub options: serde_json::Value,
}

/// The browser's answer to a passkey sign-in ceremony.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PasskeyLogin {
    /// From [`WebauthnChallenge`].
    pub challenge_id: Uuid,
    /// The `PublicKeyCredential`, in the WebAuthn JSON format.
    #[schema(value_type = std::collections::HashMap<String, serde_json::Value>)]
    pub credential: serde_json::Value,
}

/// The browser's answer to a passkey registration ceremony.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PasskeyRegistration {
    /// From [`WebauthnChallenge`].
    pub challenge_id: Uuid,
    /// The user's label for the passkey.
    #[schema(min_length = 1, max_length = 60, example = "iPhone")]
    pub name: String,
    /// The `PublicKeyCredential`, in the WebAuthn JSON format.
    #[schema(value_type = std::collections::HashMap<String, serde_json::Value>)]
    pub credential: serde_json::Value,
}

/// A registered passkey.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Passkey {
    /// Its id.
    pub id: Uuid,
    /// The user's label.
    pub name: String,
    /// When it was registered.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: time::OffsetDateTime,
}

/// A new authenticator-app secret, to be confirmed with a first code.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TotpEnrollment {
    /// The shared secret in base32, for typing it in by hand.
    #[schema(example = "JBSWY3DPEHPK3PXP")]
    pub secret: String,
    /// The `otpauth://totp/…` URI, for the QR code.
    pub otpauth_uri: String,
}

/// A fresh set of recovery codes, shown this once. The previous set stops working.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RecoveryCodes {
    /// Ten single-use codes.
    #[schema(min_items = 10, max_items = 10)]
    pub codes: Vec<String>,
}

// ── Routes ──────────────────────────────────────────────────────────────────

/// Sends a sign-in link to the account's email, if there is one.
///
/// Always answers 202, whether or not the email has an account, so the form can't be
/// used to find out who is a member (ADR-0023). Rate-limited per address and per IP.
#[utoipa::path(
    post,
    path = "/api/auth/magic-link",
    tag = "auth",
    request_body = MagicLinkRequest,
    responses(
        (status = ACCEPTED, description = "Accepted. If the email has an account, a link valid 15 minutes is on its way."),
        (status = BAD_REQUEST, description = "`invalid_request`: malformed body", body = ErrorBody),
        (status = FORBIDDEN, description = "`bad_origin`: the `Origin` header is not the app's own", body = ErrorBody),
        (status = TOO_MANY_REQUESTS, description = "`rate_limited`", body = ErrorBody),
    ),
)]
pub(crate) async fn request_magic_link(
    ApiJson(_request): ApiJson<MagicLinkRequest>,
) -> Result<StatusCode, ApiError> {
    Err(ApiError::not_implemented())
}

/// Uses a magic link (sign-in, or the email check of a join request).
///
/// Sets a short-lived session cookie for the next step: `second_factor` (`next: totp` or
/// `passkey`) or `enrollment` (`next: enroll`, a newcomer from a join request).
#[utoipa::path(
    post,
    path = "/api/auth/magic-link/verify",
    tag = "auth",
    request_body = TokenRequest,
    responses(
        (status = OK, description = "Link accepted; `Set-Cookie` carries the next step's session", body = SignInStep),
        (status = BAD_REQUEST, description = "`invalid_token`: unknown, expired or used link; `invalid_request`: malformed body", body = ErrorBody),
        (status = FORBIDDEN, description = "`bad_origin`", body = ErrorBody),
        (status = TOO_MANY_REQUESTS, description = "`rate_limited`", body = ErrorBody),
    ),
)]
pub(crate) async fn verify_magic_link(
    ApiJson(_request): ApiJson<TokenRequest>,
) -> Result<axum::Json<SignInStep>, ApiError> {
    Err(ApiError::not_implemented())
}

/// Checks an authenticator-app code: finishes a sign-in (`second_factor` session), or
/// re-authenticates a signed-in user (step-up, refreshes `authenticated_at`).
#[utoipa::path(
    post,
    path = "/api/auth/totp/verify",
    tag = "auth",
    request_body = TotpCode,
    responses(
        (status = NO_CONTENT, description = "Signed in or re-authenticated; `Set-Cookie` carries the new active session"),
        (status = BAD_REQUEST, description = "`invalid_code`: wrong or reused code; `invalid_request`", body = ErrorBody),
        (status = UNAUTHORIZED, description = "`unauthenticated`: no `second_factor` or active session", body = ErrorBody),
        (status = FORBIDDEN, description = "`bad_origin`", body = ErrorBody),
        (status = TOO_MANY_REQUESTS, description = "`rate_limited`: too many wrong codes", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn verify_totp(
    _session: SignInOrStepUp,
    ApiJson(_request): ApiJson<TotpCode>,
) -> Result<StatusCode, ApiError> {
    Err(ApiError::not_implemented())
}

/// Finishes a sign-in with a recovery code instead of the authenticator app. The code
/// is used up.
#[utoipa::path(
    post,
    path = "/api/auth/recovery/verify",
    tag = "auth",
    request_body = RecoveryCode,
    responses(
        (status = NO_CONTENT, description = "Signed in; `Set-Cookie` carries the active session"),
        (status = BAD_REQUEST, description = "`invalid_code`; `invalid_request`", body = ErrorBody),
        (status = UNAUTHORIZED, description = "`unauthenticated`: no `second_factor` session", body = ErrorBody),
        (status = FORBIDDEN, description = "`bad_origin`", body = ErrorBody),
        (status = TOO_MANY_REQUESTS, description = "`rate_limited`", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn verify_recovery_code(
    _session: SecondFactorSession,
    ApiJson(_request): ApiJson<RecoveryCode>,
) -> Result<StatusCode, ApiError> {
    Err(ApiError::not_implemented())
}

/// Starts a passkey sign-in (discoverable credential: no email needed).
#[utoipa::path(
    post,
    path = "/api/auth/passkey/login/options",
    tag = "auth",
    responses(
        (status = OK, description = "Options for `navigator.credentials.get()`", body = WebauthnChallenge),
        (status = FORBIDDEN, description = "`bad_origin`", body = ErrorBody),
        (status = TOO_MANY_REQUESTS, description = "`rate_limited`", body = ErrorBody),
    ),
)]
pub(crate) async fn passkey_login_options() -> Result<axum::Json<WebauthnChallenge>, ApiError> {
    Err(ApiError::not_implemented())
}

/// Finishes a passkey sign-in. With an active session of the same account, it is a
/// step-up instead and refreshes `authenticated_at`.
#[utoipa::path(
    post,
    path = "/api/auth/passkey/login/verify",
    tag = "auth",
    request_body = PasskeyLogin,
    responses(
        (status = NO_CONTENT, description = "Signed in; `Set-Cookie` carries the active session"),
        (status = BAD_REQUEST, description = "`invalid_credential`: unknown ceremony or failed verification; `invalid_request`", body = ErrorBody),
        (status = FORBIDDEN, description = "`bad_origin`", body = ErrorBody),
        (status = TOO_MANY_REQUESTS, description = "`rate_limited`", body = ErrorBody),
    ),
)]
pub(crate) async fn passkey_login_verify(
    MaybeSession(_session): MaybeSession,
    ApiJson(_request): ApiJson<PasskeyLogin>,
) -> Result<StatusCode, ApiError> {
    Err(ApiError::not_implemented())
}

/// Starts registering a passkey: a new account's first factor (`enrollment` session), or
/// one more for a signed-in user who re-authenticated in the last 10 minutes.
#[utoipa::path(
    post,
    path = "/api/auth/passkey/register/options",
    tag = "auth",
    responses(
        (status = OK, description = "Options for `navigator.credentials.create()`", body = WebauthnChallenge),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`reauthentication_required`: re-authenticate first; `bad_origin`", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn passkey_register_options(
    _session: EnrollmentOrRecentAuth,
) -> Result<axum::Json<WebauthnChallenge>, ApiError> {
    Err(ApiError::not_implemented())
}

/// Finishes registering a passkey. During enrollment, it completes the account: the
/// answer sets an active session cookie.
#[utoipa::path(
    post,
    path = "/api/auth/passkey/register/verify",
    tag = "auth",
    request_body = PasskeyRegistration,
    responses(
        (status = CREATED, description = "Registered (during enrollment, `Set-Cookie` carries the new active session)", body = Passkey),
        (status = BAD_REQUEST, description = "`invalid_credential`; `invalid_request`", body = ErrorBody),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`reauthentication_required`; `bad_origin`", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn passkey_register_verify(
    _session: EnrollmentOrRecentAuth,
    ApiJson(_request): ApiJson<PasskeyRegistration>,
) -> Result<(StatusCode, axum::Json<Passkey>), ApiError> {
    Err(ApiError::not_implemented())
}

/// Starts setting up an authenticator app; replaces an unconfirmed one. The secret is
/// stored sealed with the account's data key (ADR-0007).
#[utoipa::path(
    post,
    path = "/api/auth/totp/enroll",
    tag = "auth",
    responses(
        (status = OK, description = "The secret to scan; confirm it with a first code", body = TotpEnrollment),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`reauthentication_required`; `bad_origin`", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn enroll_totp(
    _session: EnrollmentOrRecentAuth,
) -> Result<axum::Json<TotpEnrollment>, ApiError> {
    Err(ApiError::not_implemented())
}

/// Confirms the authenticator app with a first code. During enrollment, it completes the
/// account: the answer sets an active session cookie.
#[utoipa::path(
    post,
    path = "/api/auth/totp/confirm",
    tag = "auth",
    request_body = TotpCode,
    responses(
        (status = NO_CONTENT, description = "Confirmed (during enrollment, `Set-Cookie` carries the new active session)"),
        (status = BAD_REQUEST, description = "`invalid_code`; `invalid_request`", body = ErrorBody),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`reauthentication_required`; `bad_origin`", body = ErrorBody),
        (status = CONFLICT, description = "`conflict`: no authenticator app waiting for confirmation", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn confirm_totp(
    _session: EnrollmentOrRecentAuth,
    ApiJson(_request): ApiJson<TotpCode>,
) -> Result<StatusCode, ApiError> {
    Err(ApiError::not_implemented())
}

/// Issues ten new recovery codes (shown once) and voids the previous ones. Needs a
/// re-authentication in the last 10 minutes; right after enrollment, that is the case.
#[utoipa::path(
    post,
    path = "/api/auth/recovery-codes",
    tag = "auth",
    responses(
        (status = OK, description = "The new codes; store them offline", body = RecoveryCodes),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`reauthentication_required`; `bad_origin`", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn regenerate_recovery_codes(
    _user: RecentAuth,
) -> Result<axum::Json<RecoveryCodes>, ApiError> {
    Err(ApiError::not_implemented())
}

/// Uses an enrollment link (the founder's, from `api admin create-founder`): sets an
/// `enrollment` session cookie to register the account's first factors.
#[utoipa::path(
    post,
    path = "/api/auth/enroll",
    tag = "auth",
    request_body = TokenRequest,
    responses(
        (status = OK, description = "Link accepted; `Set-Cookie` carries the enrollment session", body = SignInStep),
        (status = BAD_REQUEST, description = "`invalid_token`: unknown, expired, revoked or used link; `invalid_request`", body = ErrorBody),
        (status = FORBIDDEN, description = "`bad_origin`", body = ErrorBody),
        (status = TOO_MANY_REQUESTS, description = "`rate_limited`", body = ErrorBody),
    ),
)]
pub(crate) async fn enroll(
    ApiJson(_request): ApiJson<TokenRequest>,
) -> Result<axum::Json<SignInStep>, ApiError> {
    Err(ApiError::not_implemented())
}

/// Signs out: deletes the session on the server and the cookie in the browser.
///
/// Idempotent: without a valid session it still answers 204 and clears the cookie.
#[utoipa::path(
    post,
    path = "/api/auth/logout",
    tag = "auth",
    responses(
        (status = NO_CONTENT, description = "Signed out; `Set-Cookie` deletes the session cookie"),
        (status = FORBIDDEN, description = "`bad_origin`", body = ErrorBody),
    ),
)]
pub(crate) async fn logout(
    State(state): State<AppState>,
    MaybeSession(session): MaybeSession,
) -> Result<impl IntoResponse, ApiError> {
    if let Some(session) = session {
        let (id, user) = (session.id, session.user_id);
        with_user(&state.db, user, |tx| {
            Box::pin(async move {
                sqlx::query!(
                    "DELETE FROM sessions WHERE id = $1 AND user_id = $2",
                    id,
                    user.as_uuid()
                )
                .execute(&mut *tx)
                .await
            })
        })
        .await?;
    }
    Ok((
        StatusCode::NO_CONTENT,
        [(SET_COOKIE, clear_session_cookie())],
    ))
}
