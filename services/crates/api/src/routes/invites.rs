//! Invite links before sign-in (ADR-0026): what a link shows, and asking to join.
//!
//! The token travels in the request body, never in a URL path: paths end up in proxy
//! and server logs, while Caddy redacts query strings and never logs bodies. The web page
//! receives it as `/<locale>/invite?token=…`.
//!
//! The contract only, for now (`501 not_implemented`).

use axum::Json;
use axum::http::StatusCode;
use pfl_db::Locale;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::AppState;
use crate::error::{ApiError, ApiJson, ErrorBody};
use crate::routes::auth::TokenRequest;

pub(crate) fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(preview_invite))
        .routes(routes!(request_to_join))
}

/// Whether an invite link can still be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InviteStatus {
    /// It can be used to ask to join.
    Valid,
    /// It expired: ask the person who shared it for a new one.
    Expired,
}

/// What an invite link shows to someone not signed in: nothing about members or
/// portfolios, and only the status once it has expired.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InvitePreview {
    /// Whether it can be used.
    pub status: InviteStatus,
    /// The circle's name; `null` once expired.
    #[schema(example = "Lunch club")]
    pub circle_name: Option<String>,
    /// Who issued the link; `null` once expired, or if they no longer have an account.
    #[schema(example = "Camille")]
    pub inviter_display_name: Option<String>,
}

/// Asking to join a circle through its invite link.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct JoinRequestCreate {
    /// The invite link's token.
    #[schema(
        min_length = 43,
        max_length = 43,
        example = "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
    )]
    pub token: String,
    /// The requester's email: a magic link is sent there to verify it.
    #[schema(min_length = 3, max_length = 254, example = "hugo@example.test")]
    pub email: String,
    /// The name the circle's admins (and later its members) will see.
    #[schema(min_length = 1, max_length = 60, example = "Hugo")]
    pub display_name: String,
    /// Language of the emails, and of the account if one is created.
    pub locale: Locale,
}

/// What an invite link points to.
#[utoipa::path(
    post,
    path = "/api/invites/preview",
    tag = "invites",
    request_body = TokenRequest,
    responses(
        (status = OK, description = "The preview", body = InvitePreview),
        (status = BAD_REQUEST, description = "`invalid_request`", body = ErrorBody),
        (status = FORBIDDEN, description = "`bad_origin`", body = ErrorBody),
        (status = NOT_FOUND, description = "`not_found`: unknown or revoked link", body = ErrorBody),
        (status = TOO_MANY_REQUESTS, description = "`rate_limited`", body = ErrorBody),
    ),
)]
pub(crate) async fn preview_invite(
    ApiJson(_request): ApiJson<TokenRequest>,
) -> Result<Json<InvitePreview>, ApiError> {
    Err(ApiError::not_implemented())
}

/// Asks to join the link's circle. Sends a magic link to the email; using it verifies the
/// address and continues with sign-in (existing account) or enrollment (newcomer). The
/// circle's admins are told once the email is verified.
///
/// Always answers 202 for a well-formed request, whatever the link or the email, so it
/// reveals nothing (an invalid link, an existing member). Rate-limited per link, per
/// email and per IP.
#[utoipa::path(
    post,
    path = "/api/invites/join-requests",
    tag = "invites",
    request_body = JoinRequestCreate,
    responses(
        (status = ACCEPTED, description = "Accepted: check your email"),
        (status = BAD_REQUEST, description = "`invalid_request`", body = ErrorBody),
        (status = FORBIDDEN, description = "`bad_origin`", body = ErrorBody),
        (status = TOO_MANY_REQUESTS, description = "`rate_limited`", body = ErrorBody),
    ),
)]
pub(crate) async fn request_to_join(
    ApiJson(_request): ApiJson<JoinRequestCreate>,
) -> Result<StatusCode, ApiError> {
    Err(ApiError::not_implemented())
}
