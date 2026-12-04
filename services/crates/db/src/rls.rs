//! Row-level security plumbing ([ADR-0025]): run SQL on behalf of one user.
//!
//! Every table holding user or circle data has forced RLS, and every policy keys on the
//! transaction-local setting `app.user_id`. Without it a transaction sees no row and can
//! write none. So every query on behalf of a user runs through [`with_user`] (or
//! [`begin_as`] when the transaction must outlive one closure):
//!
//! ```ignore
//! let me = with_user(&db, user, |tx| Box::pin(async move {
//!     sqlx::query_as!(Me, "SELECT … FROM users WHERE id = $1", user.as_uuid())
//!         .fetch_one(&mut *tx)
//!         .await
//! }))
//! .await?;
//! ```
//!
//! The setting is made with `set_config(…, true)`: it lasts for the transaction only, so
//! a pooled connection never carries one user's identity into the next request.
//!
//! RLS is the second net, not the first: queries still scope by the caller explicitly
//! (`WHERE user_id = $1`), and the api's extractors decide who the caller is.
//!
//! [ADR-0025]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0025-row-level-security-three-db-roles.md

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

/// The Postgres setting every RLS policy reads, through `app_current_user_id()`.
pub const USER_SETTING: &str = "app.user_id";

/// The id of the user a transaction acts for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UserId(Uuid);

impl UserId {
    /// Wraps a user id.
    pub const fn new(id: Uuid) -> Self {
        Self(id)
    }

    /// The raw id, for query parameters.
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl From<Uuid> for UserId {
    fn from(id: Uuid) -> Self {
        Self(id)
    }
}

impl fmt::Display for UserId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A boxed, sendable future, as returned by the closure given to [`with_user`].
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Makes the current transaction act for `user`, until it ends.
///
/// Must be called inside a transaction: outside one, the setting would vanish with the
/// statement and the next queries would see nothing (safe, but surely a bug).
pub async fn act_as(conn: &mut PgConnection, user: UserId) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "SELECT set_config('app.user_id', $1, true)",
        user.0.to_string()
    )
    .fetch_one(conn)
    .await
    .map(|_| ())
}

/// Starts a transaction acting for `user`. Dropping it without `commit` rolls back.
pub async fn begin_as(
    pool: &PgPool,
    user: UserId,
) -> Result<Transaction<'static, Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    act_as(&mut tx, user).await?;
    Ok(tx)
}

/// Runs `work` in a transaction acting for `user`: commits when it returns `Ok`, rolls
/// back when it returns `Err` (or panics).
pub async fn with_user<T, E, F>(pool: &PgPool, user: UserId, work: F) -> Result<T, E>
where
    F: for<'c> FnOnce(&'c mut PgConnection) -> BoxFuture<'c, Result<T, E>>,
    E: From<sqlx::Error>,
{
    let mut tx = begin_as(pool, user).await?;
    let value = work(&mut tx).await?;
    tx.commit().await?;
    Ok(value)
}
