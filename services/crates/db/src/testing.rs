//! Test support (feature `testing`): a fresh database set up exactly like production.
//!
//! `#[sqlx::test]` hands each test an empty database and a superuser pool. [`TestDb::new`]
//! turns it into what the `migrate` job leaves behind in production: the three roles
//! exist, `pfl_migrator` owns the database and applied every migration (so it owns every
//! table and every SECURITY DEFINER function), and the services connect as `pfl_api` and
//! `pfl_worker`, subject to row-level security.
//!
//! ```ignore
//! #[sqlx::test(migrations = false)]
//! async fn members_only(pool: PgPool) {
//!     let db = TestDb::new(pool).await;
//!     // fixtures through db.admin (superuser), assertions through db.api
//! }
//! ```
//!
//! The roles are created with the fixed password [`TEST_ROLE_PASSWORD`], so these helpers
//! refuse to work on a cluster whose roles have real passwords: run the tests against a
//! throwaway Postgres (`just test-db`), never against the stack's database.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "test support: a failed setup must stop the test loudly"
)]

use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

/// Password of the three roles on throwaway test clusters. Not a secret.
pub const TEST_ROLE_PASSWORD: &str = "pfl-test-only";

/// Idempotent SQL creating the three roles with [`TEST_ROLE_PASSWORD`].
pub const ROLES_SQL: &str = include_str!("testing/roles.sql");

/// A migrated test database and one pool per role.
#[derive(Debug, Clone)]
pub struct TestDb {
    /// The superuser pool from `#[sqlx::test]`. For fixtures only: it bypasses RLS.
    pub admin: PgPool,
    /// Connected as `pfl_api`.
    pub api: PgPool,
    /// Connected as `pfl_worker`.
    pub worker: PgPool,
}

impl TestDb {
    /// Creates the roles if needed, hands the database to `pfl_migrator`, applies every
    /// migration as `pfl_migrator`, and connects as `pfl_api` and `pfl_worker`.
    pub async fn new(admin: PgPool) -> Self {
        sqlx::raw_sql(ROLES_SQL)
            .execute(&admin)
            .await
            .expect("creating the test roles");
        sqlx::raw_sql(
            "DO $$ BEGIN \
             EXECUTE format('ALTER DATABASE %I OWNER TO pfl_migrator', current_database()); \
             END $$",
        )
        .execute(&admin)
        .await
        .expect("handing the test database to pfl_migrator");

        let migrator = connect_as(&admin, "pfl_migrator", 1).await;
        crate::MIGRATOR
            .run(&migrator)
            .await
            .expect("applying the migrations as pfl_migrator");
        migrator.close().await;

        let api = connect_as(&admin, "pfl_api", 4).await;
        let worker = connect_as(&admin, "pfl_worker", 6).await;
        Self { admin, api, worker }
    }

    /// Closes every pool, so `#[sqlx::test]` can drop the database right away.
    pub async fn close(&self) {
        self.api.close().await;
        self.worker.close().await;
    }
}

/// A pool on the same test database, logged in as `role` with [`TEST_ROLE_PASSWORD`].
pub async fn connect_as(admin: &PgPool, role: &str, max_connections: u32) -> PgPool {
    let options = admin
        .connect_options()
        .as_ref()
        .clone()
        .username(role)
        .password(TEST_ROLE_PASSWORD);
    PgPoolOptions::new()
        .max_connections(max_connections)
        .idle_timeout(Duration::from_secs(1))
        .connect_with(options)
        .await
        .unwrap_or_else(|error| {
            panic!(
                "could not log in as {role} with the test password ({error}). The Rust tests \
                 need a throwaway Postgres (`just test-db`), never the stack's database, whose \
                 roles have real passwords."
            )
        })
}
