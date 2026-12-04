//! Enrollment links: one-time links that let an account register its first passkey or
//! authenticator app (ADR-0023). The founder gets one from `api admin create-founder`.

use std::time::Duration;

use pfl_db::{Locale, UserId};
use sqlx::PgConnection;
use time::OffsetDateTime;

use crate::origin::PublicOrigin;
use crate::session::Token;

/// How long an enrollment link stays valid (the database caps it at 24 hours too).
pub const LIFETIME: Duration = Duration::from_hours(24);

/// A link just issued. The token in it is shown once: only its hash is stored.
#[derive(Debug, Clone)]
pub struct EnrollmentLink {
    /// `https://<origin>/<locale>/auth/enroll?token=<token>`.
    pub url: String,
    /// When it stops working.
    pub expires_at: OffsetDateTime,
}

/// Issues a new enrollment link for `user`, revoking any earlier one still open. Must run
/// in a transaction acting for `user`.
pub async fn issue(
    conn: &mut PgConnection,
    user: UserId,
    locale: Locale,
    origin: &PublicOrigin,
) -> Result<EnrollmentLink, sqlx::Error> {
    sqlx::query!(
        "UPDATE enrollment_tokens SET revoked_at = now()
         WHERE user_id = $1 AND used_at IS NULL AND revoked_at IS NULL",
        user.as_uuid(),
    )
    .execute(&mut *conn)
    .await?;
    let token = Token::generate();
    let expires_at = sqlx::query_scalar!(
        "INSERT INTO enrollment_tokens (user_id, token_hash, expires_at)
         VALUES ($1, $2, now() + $3 * interval '1 second')
         RETURNING expires_at",
        user.as_uuid(),
        token.hash().as_slice(),
        f64::from(u32::try_from(LIFETIME.as_secs()).unwrap_or(u32::MAX)),
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(EnrollmentLink {
        url: origin.url(&format!("/{locale}/auth/enroll?token={}", token.expose())),
        expires_at,
    })
}
