//! The signed-in user and their sessions (ADR-0024): who am I, where am I signed in,
//! and cutting a device off.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::response::{IntoResponse, Response};
use pfl_db::Locale;
use pfl_db::rls::with_user;
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::AppState;
use crate::error::{ApiError, ApiPath, ErrorBody, ErrorCode};
use crate::session::{CurrentUser, clear_session_cookie};

pub(crate) fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(me))
        .routes(routes!(list_sessions))
        .routes(routes!(revoke_session))
        .routes(routes!(revoke_other_sessions))
}

/// The signed-in user.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Me {
    /// Their id.
    pub id: Uuid,
    /// Their email address.
    #[schema(example = "camille@example.test")]
    pub email: String,
    /// The name their circles see.
    #[schema(example = "Camille")]
    pub display_name: String,
    /// Their language.
    pub locale: Locale,
    /// Their last full second factor (sign-in or step-up). Sensitive actions need it to be
    /// less than 10 minutes old.
    #[serde(with = "time::serde::rfc3339")]
    pub authenticated_at: OffsetDateTime,
}

/// One signed-in browser or device.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SessionSummary {
    /// Its id, for `DELETE /api/sessions/{id}`.
    pub id: Uuid,
    /// When it signed in.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When it was last used (refreshed at most once a minute).
    #[serde(with = "time::serde::rfc3339")]
    pub last_seen_at: OffsetDateTime,
    /// When it ends at the latest (30 days after sign-in; 7 days without use end it sooner).
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    /// The browser's `User-Agent` when it signed in, to recognise the device.
    pub user_agent: Option<String>,
    /// True for the session making this request.
    pub current: bool,
}

/// The signed-in user's active sessions, most recently used first.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SessionList {
    /// The sessions.
    pub sessions: Vec<SessionSummary>,
}

/// How many sessions were ended.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RevokedSessions {
    /// Sessions deleted, the current one excluded.
    #[schema(example = 2)]
    pub revoked: u64,
}

/// Who is signed in.
#[utoipa::path(
    get,
    path = "/api/me",
    tag = "account",
    responses(
        (status = OK, description = "The signed-in user", body = Me),
        (status = UNAUTHORIZED, description = "`unauthenticated`: no active session", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn me(
    user: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<Me>, ApiError> {
    let id = user.user_id;
    let row = with_user(&state.db, id, |tx| {
        Box::pin(async move {
            sqlx::query!(
                "SELECT id, email, display_name, locale FROM users WHERE id = $1",
                id.as_uuid()
            )
            .fetch_one(&mut *tx)
            .await
        })
    })
    .await?;
    Ok(Json(Me {
        id: row.id,
        email: row.email,
        display_name: row.display_name,
        locale: row.locale.parse().map_err(|_| ErrorCode::Internal)?,
        authenticated_at: user.authenticated_at,
    }))
}

/// Where the user is signed in: their active sessions.
#[utoipa::path(
    get,
    path = "/api/sessions",
    tag = "account",
    responses(
        (status = OK, description = "Active sessions, most recently used first", body = SessionList),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn list_sessions(
    user: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<SessionList>, ApiError> {
    let id = user.user_id;
    let rows = with_user(&state.db, id, |tx| {
        Box::pin(async move {
            sqlx::query!(
                "SELECT id, created_at, last_seen_at, expires_at, user_agent
                 FROM sessions
                 WHERE user_id = $1 AND stage = 'active'
                   AND expires_at > now() AND last_seen_at > now() - interval '7 days'
                 ORDER BY last_seen_at DESC, created_at DESC",
                id.as_uuid()
            )
            .fetch_all(&mut *tx)
            .await
        })
    })
    .await?;
    let sessions = rows
        .into_iter()
        .map(|row| SessionSummary {
            current: row.id == user.session_id,
            id: row.id,
            created_at: row.created_at,
            last_seen_at: row.last_seen_at,
            expires_at: row.expires_at,
            user_agent: row.user_agent,
        })
        .collect();
    Ok(Json(SessionList { sessions }))
}

/// Ends one of the user's sessions (another device, or this one). Ending the current
/// session also deletes its cookie.
#[utoipa::path(
    delete,
    path = "/api/sessions/{id}",
    tag = "account",
    params(("id" = Uuid, Path, description = "The session to end")),
    responses(
        (status = NO_CONTENT, description = "Ended"),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`bad_origin`", body = ErrorBody),
        (status = NOT_FOUND, description = "`not_found`: no such session of this user", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn revoke_session(
    user: CurrentUser,
    State(state): State<AppState>,
    ApiPath(session): ApiPath<Uuid>,
) -> Result<Response, ApiError> {
    let id = user.user_id;
    let deleted = with_user(&state.db, id, |tx| {
        Box::pin(async move {
            sqlx::query!(
                "DELETE FROM sessions WHERE id = $1 AND user_id = $2",
                session,
                id.as_uuid()
            )
            .execute(&mut *tx)
            .await
        })
    })
    .await?
    .rows_affected();
    match deleted {
        0 => Err(ErrorCode::NotFound.into()),
        _ if session == user.session_id => Ok((
            StatusCode::NO_CONTENT,
            [(SET_COOKIE, clear_session_cookie())],
        )
            .into_response()),
        _ => Ok(StatusCode::NO_CONTENT.into_response()),
    }
}

/// "Log out all my other devices": ends every session of the user but the current one.
#[utoipa::path(
    post,
    path = "/api/sessions/revoke-all",
    tag = "account",
    responses(
        (status = OK, description = "The other sessions are ended", body = RevokedSessions),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`bad_origin`", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn revoke_other_sessions(
    user: CurrentUser,
    State(state): State<AppState>,
) -> Result<Json<RevokedSessions>, ApiError> {
    let (id, current) = (user.user_id, user.session_id);
    let revoked = with_user(&state.db, id, |tx| {
        Box::pin(async move {
            sqlx::query!(
                "DELETE FROM sessions WHERE user_id = $1 AND id <> $2",
                id.as_uuid(),
                current
            )
            .execute(&mut *tx)
            .await
        })
    })
    .await?
    .rows_affected();
    Ok(Json(RevokedSessions { revoked }))
}
