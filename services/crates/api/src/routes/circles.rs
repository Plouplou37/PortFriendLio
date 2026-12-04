//! Circles, their members, invite links and join requests (ADR-0020, ADR-0026).
//!
//! Authorization follows the matrix: outsiders get `404 not_found` for any circle id
//! (no existence leak), members lacking the admin role get `403 forbidden`. Handlers ask
//! [`crate::policy`] inside the transaction acting for the caller; row-level security
//! enforces the same rules underneath.
//!
//! All of these routes are the contract only, for now (`501 not_implemented`).

use axum::Json;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::AppState;
use crate::error::{ApiError, ApiJson, ApiPath, ErrorBody};
use crate::policy::CircleRole;
use crate::session::CurrentUser;

pub(crate) fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_circles, create_circle))
        .routes(routes!(get_circle))
        .routes(routes!(list_members))
        .routes(routes!(remove_member))
        .routes(routes!(list_invites, create_invite))
        .routes(routes!(revoke_invite))
        .routes(routes!(list_join_requests))
        .routes(routes!(approve_join_request))
        .routes(routes!(reject_join_request))
}

// ── Types ───────────────────────────────────────────────────────────────────

/// A new circle. Its creator becomes its first admin.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CircleCreate {
    /// Its name.
    #[schema(min_length = 1, max_length = 80, example = "Lunch club")]
    pub name: String,
}

/// A circle, as seen by one of its members.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Circle {
    /// Its id.
    pub id: Uuid,
    /// Its name.
    #[schema(example = "Lunch club")]
    pub name: String,
    /// The caller's role in it.
    pub role: CircleRole,
    /// How many members it has.
    #[schema(example = 6)]
    pub member_count: u32,
    /// When it was created.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// The caller's circles.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CircleList {
    /// Sorted by name.
    pub circles: Vec<Circle>,
}

/// A member of a circle, as the other members see them.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Member {
    /// Their account id.
    pub user_id: Uuid,
    /// Their display name.
    #[schema(example = "Hugo")]
    pub display_name: String,
    /// Their role.
    pub role: CircleRole,
    /// When they joined.
    #[serde(with = "time::serde::rfc3339")]
    pub joined_at: OffsetDateTime,
}

/// A circle's members.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MemberList {
    /// Admins first, then by name.
    pub members: Vec<Member>,
}

/// A live invite link, as its circle's admins see it (the link itself is shown only once,
/// when created: only its hash is stored).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Invite {
    /// Its id, for `DELETE …/invites/{invite_id}`.
    pub id: Uuid,
    /// Who created it, if they still have an account.
    pub created_by_display_name: Option<String>,
    /// When it was created.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When it stops working (7 days after creation).
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

/// A circle's live invite links: none, or one.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InviteList {
    /// At most one: creating a link revokes the previous one.
    pub invites: Vec<Invite>,
}

/// A newly created invite link. The URL is shown this once.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InviteCreated {
    /// Its id.
    pub id: Uuid,
    /// The link to share: `https://<origin>/<locale>/invite?token=<token>`.
    #[schema(
        example = "https://localhost:8443/fr/invite?token=xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
    )]
    pub url: String,
    /// When it stops working (7 days).
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

/// Where a join request stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum JoinRequestStatus {
    /// Waiting for an admin.
    Pending,
    /// An admin approved it: the requester is a member.
    Approved,
    /// An admin rejected it.
    Rejected,
}

/// Someone asking to join, as the circle's admins see them.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct JoinRequest {
    /// Its id.
    pub id: Uuid,
    /// The name the requester gave.
    #[schema(example = "Hugo")]
    pub display_name: String,
    /// The requester's email address, verified by a magic link.
    #[schema(example = "hugo@example.test")]
    pub email: String,
    /// Where it stands.
    pub status: JoinRequestStatus,
    /// When it was made.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When the requester verified their email.
    #[serde(with = "time::serde::rfc3339")]
    pub email_verified_at: OffsetDateTime,
    /// When an admin decided, if one did.
    #[serde(with = "time::serde::rfc3339::option")]
    pub decided_at: Option<OffsetDateTime>,
}

/// Join requests waiting for a decision. Only requests whose email is verified are
/// shown: an unverified request proves nothing about who made it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct JoinRequestList {
    /// Oldest first.
    pub join_requests: Vec<JoinRequest>,
}

// ── Routes ──────────────────────────────────────────────────────────────────

/// The caller's circles.
#[utoipa::path(
    get,
    path = "/api/circles",
    tag = "circles",
    responses(
        (status = OK, description = "The caller's circles", body = CircleList),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn list_circles(_user: CurrentUser) -> Result<Json<CircleList>, ApiError> {
    Err(ApiError::not_implemented())
}

/// Creates a circle; the caller becomes its first admin.
#[utoipa::path(
    post,
    path = "/api/circles",
    tag = "circles",
    request_body = CircleCreate,
    responses(
        (status = CREATED, description = "Created", body = Circle),
        (status = BAD_REQUEST, description = "`invalid_request`: missing or invalid name", body = ErrorBody),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`bad_origin`", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn create_circle(
    _user: CurrentUser,
    ApiJson(_request): ApiJson<CircleCreate>,
) -> Result<(StatusCode, Json<Circle>), ApiError> {
    Err(ApiError::not_implemented())
}

/// One of the caller's circles.
#[utoipa::path(
    get,
    path = "/api/circles/{id}",
    tag = "circles",
    params(("id" = Uuid, Path, description = "The circle")),
    responses(
        (status = OK, description = "The circle", body = Circle),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = NOT_FOUND, description = "`not_found`: no such circle, or the caller is not a member", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn get_circle(
    _user: CurrentUser,
    ApiPath(_circle): ApiPath<Uuid>,
) -> Result<Json<Circle>, ApiError> {
    Err(ApiError::not_implemented())
}

/// A circle's members, for its members.
#[utoipa::path(
    get,
    path = "/api/circles/{id}/members",
    tag = "circles",
    params(("id" = Uuid, Path, description = "The circle")),
    responses(
        (status = OK, description = "The members", body = MemberList),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = NOT_FOUND, description = "`not_found`: no such circle, or the caller is not a member", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn list_members(
    _user: CurrentUser,
    ApiPath(_circle): ApiPath<Uuid>,
) -> Result<Json<MemberList>, ApiError> {
    Err(ApiError::not_implemented())
}

/// Removes a member (admins), or leaves the circle (`user_id` = the caller). A circle
/// always keeps at least one admin.
#[utoipa::path(
    delete,
    path = "/api/circles/{id}/members/{user_id}",
    tag = "circles",
    params(
        ("id" = Uuid, Path, description = "The circle"),
        ("user_id" = Uuid, Path, description = "The member to remove; the caller's own id to leave"),
    ),
    responses(
        (status = NO_CONTENT, description = "Removed"),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`forbidden`: a plain member removing someone else; `bad_origin`", body = ErrorBody),
        (status = NOT_FOUND, description = "`not_found`: no such circle or member, or the caller is not a member", body = ErrorBody),
        (status = CONFLICT, description = "`last_admin`: the circle would be left without an admin", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn remove_member(
    _user: CurrentUser,
    ApiPath((_circle, _member)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    Err(ApiError::not_implemented())
}

/// The circle's live invite link, if any (admins).
#[utoipa::path(
    get,
    path = "/api/circles/{id}/invites",
    tag = "circles",
    params(("id" = Uuid, Path, description = "The circle")),
    responses(
        (status = OK, description = "The live invite link, if any", body = InviteList),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`forbidden`: not an admin of the circle", body = ErrorBody),
        (status = NOT_FOUND, description = "`not_found`: no such circle, or the caller is not a member", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn list_invites(
    _user: CurrentUser,
    ApiPath(_circle): ApiPath<Uuid>,
) -> Result<Json<InviteList>, ApiError> {
    Err(ApiError::not_implemented())
}

/// Creates the circle's invite link (admins), valid 7 days. Regenerating: the previous
/// link is revoked in the same transaction.
#[utoipa::path(
    post,
    path = "/api/circles/{id}/invites",
    tag = "circles",
    params(("id" = Uuid, Path, description = "The circle")),
    responses(
        (status = CREATED, description = "The new link, shown this once", body = InviteCreated),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`forbidden`: not an admin of the circle; `bad_origin`", body = ErrorBody),
        (status = NOT_FOUND, description = "`not_found`: no such circle, or the caller is not a member", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn create_invite(
    _user: CurrentUser,
    ApiPath(_circle): ApiPath<Uuid>,
) -> Result<(StatusCode, Json<InviteCreated>), ApiError> {
    Err(ApiError::not_implemented())
}

/// Revokes an invite link (admins). Requests already made through it stay.
#[utoipa::path(
    delete,
    path = "/api/circles/{id}/invites/{invite_id}",
    tag = "circles",
    params(
        ("id" = Uuid, Path, description = "The circle"),
        ("invite_id" = Uuid, Path, description = "The invite link"),
    ),
    responses(
        (status = NO_CONTENT, description = "Revoked"),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`forbidden`: not an admin of the circle; `bad_origin`", body = ErrorBody),
        (status = NOT_FOUND, description = "`not_found`: no such circle or live link, or the caller is not a member", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn revoke_invite(
    _user: CurrentUser,
    ApiPath((_circle, _invite)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    Err(ApiError::not_implemented())
}

/// Join requests waiting for a decision (admins).
#[utoipa::path(
    get,
    path = "/api/circles/{id}/join-requests",
    tag = "circles",
    params(("id" = Uuid, Path, description = "The circle")),
    responses(
        (status = OK, description = "Pending, verified requests", body = JoinRequestList),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`forbidden`: not an admin of the circle", body = ErrorBody),
        (status = NOT_FOUND, description = "`not_found`: no such circle, or the caller is not a member", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn list_join_requests(
    _user: CurrentUser,
    ApiPath(_circle): ApiPath<Uuid>,
) -> Result<Json<JoinRequestList>, ApiError> {
    Err(ApiError::not_implemented())
}

/// Approves a join request (admins): the requester becomes a member and is told by email.
#[utoipa::path(
    post,
    path = "/api/circles/{id}/join-requests/{request_id}/approve",
    tag = "circles",
    params(
        ("id" = Uuid, Path, description = "The circle"),
        ("request_id" = Uuid, Path, description = "The join request"),
    ),
    responses(
        (status = OK, description = "Approved", body = JoinRequest),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`forbidden`: not an admin of the circle; `bad_origin`", body = ErrorBody),
        (status = NOT_FOUND, description = "`not_found`: no such circle or verified request, or the caller is not a member", body = ErrorBody),
        (status = CONFLICT, description = "`conflict`: already decided", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn approve_join_request(
    _user: CurrentUser,
    ApiPath((_circle, _request)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<JoinRequest>, ApiError> {
    Err(ApiError::not_implemented())
}

/// Rejects a join request (admins). The requester sees a neutral message.
#[utoipa::path(
    post,
    path = "/api/circles/{id}/join-requests/{request_id}/reject",
    tag = "circles",
    params(
        ("id" = Uuid, Path, description = "The circle"),
        ("request_id" = Uuid, Path, description = "The join request"),
    ),
    responses(
        (status = OK, description = "Rejected", body = JoinRequest),
        (status = UNAUTHORIZED, description = "`unauthenticated`", body = ErrorBody),
        (status = FORBIDDEN, description = "`forbidden`: not an admin of the circle; `bad_origin`", body = ErrorBody),
        (status = NOT_FOUND, description = "`not_found`: no such circle or verified request, or the caller is not a member", body = ErrorBody),
        (status = CONFLICT, description = "`conflict`: already decided", body = ErrorBody),
    ),
    security(("session_cookie" = [])),
)]
pub(crate) async fn reject_join_request(
    _user: CurrentUser,
    ApiPath((_circle, _request)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<JoinRequest>, ApiError> {
    Err(ApiError::not_implemented())
}
