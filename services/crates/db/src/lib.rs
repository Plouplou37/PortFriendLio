//! Postgres access shared by `api` and `worker` ([ADR-0005]).
//!
//! * [`MIGRATOR`]: the schema migrations embedded in the binaries. Only the one-shot
//!   `api migrate` job applies them, as `pfl_migrator`; Postgres advisory locks make
//!   concurrent runs safe. The services check [`schema_version`] against
//!   [`latest_migration`] instead.
//! * [`connect`]: a connection pool with timeouts on every statement, so a slow query or
//!   a forgotten transaction cannot pin a connection forever.
//! * [`rls`]: run queries on behalf of one user, under row-level security ([ADR-0025]).
//! * [`outbox`]: the producer side of the transactional outbox ([ADR-0011]), including
//!   the email job contract ([`outbox::email`]).
//! * `testing` (feature `testing`): a migrated test database with the three roles.
//!
//! The `importer` must never depend on this crate: it parses untrusted files and has no
//! route to the database ([ADR-0012]). `deny.toml` enforces that.
//!
//! [ADR-0005]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0005-postgresql.md
//! [ADR-0011]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0011-transactional-outbox-postgres-queue.md
//! [ADR-0012]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0012-network-segmentation-single-entry.md
//! [ADR-0025]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0025-row-level-security-three-db-roles.md

mod locale;
pub mod outbox;
pub mod rls;
#[cfg(feature = "testing")]
pub mod testing;

pub use locale::{Locale, UnsupportedLocale};
pub use rls::UserId;

use std::str::FromStr;
use std::time::Duration;

use secrecy::{ExposeSecret, SecretString};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

/// The schema migrations in `services/migrations`, embedded at compile time.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

/// SQLSTATE raised when something tries to update, delete or truncate the ledger.
pub const APPEND_ONLY_VIOLATION: &str = "PF001";

/// The version of the newest migration compiled into this binary.
pub fn latest_migration() -> i64 {
    MIGRATOR.iter().map(|m| m.version).max().unwrap_or_default()
}

/// The newest migration applied to the database (`app_schema_version()`), or `None`
/// before the first one.
pub async fn schema_version(pool: &PgPool) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar!("SELECT app_schema_version()")
        .fetch_one(pool)
        .await
}

/// Errors while opening the pool.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// The URL could not be parsed. The parser error is dropped on purpose: it may quote
    /// the URL, password included.
    #[error("DATABASE_URL is not a valid Postgres connection URL")]
    InvalidUrl,
    /// Postgres stayed unreachable until the startup deadline.
    #[error("Postgres was still unreachable after {0:?}")]
    Unreachable(Duration, #[source] sqlx::Error),
}

/// Pool tuning. The defaults suit a small pilot on one machine.
#[derive(Debug, Clone)]
pub struct PoolSettings {
    /// Shown in `pg_stat_activity`, so an operator can tell services apart.
    pub application_name: &'static str,
    /// Upper bound on open connections.
    pub max_connections: u32,
    /// How long a caller waits for a free connection before giving up.
    pub acquire_timeout: Duration,
    /// Server-side cap on any single statement.
    pub statement_timeout: Duration,
    /// Server-side cap on a transaction left idle (a bug, not a feature).
    pub idle_in_transaction_timeout: Duration,
}

impl PoolSettings {
    /// Defaults for the given service name.
    pub fn new(application_name: &'static str) -> Self {
        Self {
            application_name,
            max_connections: 10,
            acquire_timeout: Duration::from_secs(5),
            statement_timeout: Duration::from_secs(15),
            idle_in_transaction_timeout: Duration::from_secs(60),
        }
    }
}

/// Builds connection options from a secret URL plus the per-session timeouts.
pub fn connect_options(
    url: &SecretString,
    settings: &PoolSettings,
) -> Result<PgConnectOptions, DbError> {
    let options =
        PgConnectOptions::from_str(url.expose_secret()).map_err(|_| DbError::InvalidUrl)?;
    Ok(options
        .application_name(settings.application_name)
        .options([
            ("statement_timeout", millis(settings.statement_timeout)),
            (
                "idle_in_transaction_session_timeout",
                millis(settings.idle_in_transaction_timeout),
            ),
        ]))
}

fn millis(duration: Duration) -> String {
    format!("{}ms", duration.as_millis())
}

/// Creates a pool without connecting yet. Connections are opened on first use.
pub fn lazy_pool(options: PgConnectOptions, settings: &PoolSettings) -> PgPool {
    PgPoolOptions::new()
        .max_connections(settings.max_connections)
        .acquire_timeout(settings.acquire_timeout)
        .connect_lazy_with(options)
}

/// Opens a pool and waits until Postgres answers, retrying with backoff until `deadline`.
///
/// Containers start in any order, so a short wait at startup is normal. Past the
/// deadline the service exits and its restart policy takes over.
pub async fn connect(
    url: &SecretString,
    settings: &PoolSettings,
    deadline: Duration,
) -> Result<PgPool, DbError> {
    let pool = lazy_pool(connect_options(url, settings)?, settings);
    let started = tokio::time::Instant::now();
    let mut delay = Duration::from_millis(250);
    loop {
        match ping(&pool).await {
            Ok(()) => return Ok(pool),
            Err(error) if started.elapsed() + delay < deadline => {
                tracing::warn!(%error, retry_in_ms = delay.as_millis(), "postgres not reachable yet");
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(Duration::from_secs(5));
            }
            Err(error) => return Err(DbError::Unreachable(deadline, error)),
        }
    }
}

/// Cheapest possible round trip, used by readiness checks.
pub async fn ping(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT 1").execute(pool).await.map(|_| ())
}
