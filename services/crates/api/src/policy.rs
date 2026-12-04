//! The central authorization layer (ADR-0020): every circle-scoped handler asks here,
//! inside the transaction acting for the caller, never re-implementing the checks.
//!
//! The answers follow the authorization matrix: someone outside a circle gets
//! `404 not_found` (no existence leak), a member lacking the role gets `403 forbidden`.
//! Row-level security enforces the same rules again underneath.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::{ApiError, ErrorCode};

/// A member's role in a circle.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CircleRole {
    /// Manages members, invite links and join requests.
    Admin,
    /// Sees what the circle shares.
    Member,
}

impl CircleRole {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "admin" => Some(Self::Admin),
            "member" => Some(Self::Member),
            _ => None,
        }
    }
}

/// The caller's role in `circle`, or `None` when they are not a member. Must run in a
/// transaction acting for the caller.
pub async fn circle_role(
    conn: &mut PgConnection,
    circle: Uuid,
) -> Result<Option<CircleRole>, sqlx::Error> {
    let role = sqlx::query_scalar!("SELECT app_circle_role($1)", circle)
        .fetch_one(conn)
        .await?;
    Ok(role.as_deref().and_then(CircleRole::parse))
}

/// The caller must be a member of `circle`: `404 not_found` otherwise.
pub async fn require_member(conn: &mut PgConnection, circle: Uuid) -> Result<CircleRole, ApiError> {
    circle_role(conn, circle)
        .await?
        .ok_or_else(|| ErrorCode::NotFound.into())
}

/// The caller must be an admin of `circle`: `404 not_found` for outsiders, `403 forbidden`
/// for plain members.
pub async fn require_admin(conn: &mut PgConnection, circle: Uuid) -> Result<(), ApiError> {
    match require_member(conn, circle).await? {
        CircleRole::Admin => Ok(()),
        CircleRole::Member => Err(ErrorCode::Forbidden.into()),
    }
}
