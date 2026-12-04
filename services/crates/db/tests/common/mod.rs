//! A small, fixed world shared by the RLS and definer-function tests.
//!
//! ```text
//! circle Alpha: alice (admin), carol (member)        alice's portfolio is shared here
//! circle Bravo: bob (admin)                          bob's portfolio is shared here
//! carol asked to join Bravo (verified, pending)      dave has an account and no circle
//! ```
//!
//! Every row is written through the superuser pool, so the fixtures never depend on the
//! policies they are used to test.

#![allow(
    dead_code,
    clippy::unwrap_used,
    reason = "shared by several test binaries, each using part of it"
)]

use pfl_db::UserId;
use pfl_db::testing::TestDb;
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

pub const INSUFFICIENT_PRIVILEGE: &str = "42501";

pub struct World {
    pub db: TestDb,
    pub alice: Uuid,
    pub bob: Uuid,
    pub carol: Uuid,
    pub dave: Uuid,
    pub alpha: Uuid,
    pub bravo: Uuid,
    pub alice_portfolio: Uuid,
    pub bob_portfolio: Uuid,
    pub carol_request: Uuid,
}

impl World {
    pub async fn new(pool: PgPool) -> Self {
        let db = TestDb::new(pool).await;
        let admin = &db.admin;
        let alice = user(admin, "Alice").await;
        let bob = user(admin, "Bob").await;
        let carol = user(admin, "Carol").await;
        let dave = user(admin, "Dave").await;
        let alpha = circle(admin, "Alpha", alice).await;
        let bravo = circle(admin, "Bravo", bob).await;
        member(admin, alpha, alice, "admin").await;
        member(admin, alpha, carol, "member").await;
        member(admin, bravo, bob, "admin").await;
        for (circle_id, admin_id, byte) in [(alpha, alice, 1_u8), (bravo, bob, 2)] {
            sqlx::query(
                "INSERT INTO circle_invites (circle_id, token_hash, created_by, expires_at)
                 VALUES ($1, $2, $3, now() + interval '7 days')",
            )
            .bind(circle_id)
            .bind(vec![byte; 32])
            .bind(admin_id)
            .execute(admin)
            .await
            .unwrap();
        }
        let carol_request: Uuid = sqlx::query_scalar(
            "INSERT INTO join_requests (circle_id, email, display_name, locale, user_id, email_verified_at)
             VALUES ($1, 'carol@example.test', 'Carol', 'fr', $2, now()) RETURNING id",
        )
        .bind(bravo)
        .bind(carol)
        .fetch_one(admin)
        .await
        .unwrap();
        for (owner, byte) in [(alice, 11_u8), (bob, 12), (carol, 13), (dave, 14)] {
            sqlx::query(
                "INSERT INTO sessions (user_id, token_hash, stage, expires_at, authenticated_at)
                 VALUES ($1, $2, 'active', now() + interval '30 days', now())",
            )
            .bind(owner)
            .bind(vec![byte; 32])
            .execute(admin)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO user_keys (user_id, key_version, master_key_version, wrapped_dek)
                 VALUES ($1, 1, 1, $2)",
            )
            .bind(owner)
            .bind(fake_wrapped_key())
            .execute(admin)
            .await
            .unwrap();
        }
        let alice_portfolio = portfolio(admin, alice, alpha).await;
        let bob_portfolio = portfolio(admin, bob, bravo).await;
        Self {
            db,
            alice,
            bob,
            carol,
            dave,
            alpha,
            bravo,
            alice_portfolio,
            bob_portfolio,
            carol_request,
        }
    }

    /// The api's pool.
    pub fn api(&self) -> &PgPool {
        &self.db.api
    }

    /// The superuser pool, for fixtures and for checking what really happened.
    pub fn admin(&self) -> &PgPool {
        &self.db.admin
    }
}

async fn user(admin: &PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO users (email, display_name) VALUES ($1, $2) RETURNING id")
        .bind(format!("{}@example.test", name.to_lowercase()))
        .bind(name)
        .fetch_one(admin)
        .await
        .unwrap()
}

async fn circle(admin: &PgPool, name: &str, created_by: Uuid) -> Uuid {
    sqlx::query_scalar("INSERT INTO circles (name, created_by) VALUES ($1, $2) RETURNING id")
        .bind(name)
        .bind(created_by)
        .fetch_one(admin)
        .await
        .unwrap()
}

async fn member(admin: &PgPool, circle_id: Uuid, user_id: Uuid, role: &str) {
    sqlx::query("INSERT INTO circle_members (circle_id, user_id, role) VALUES ($1, $2, $3)")
        .bind(circle_id)
        .bind(user_id)
        .bind(role)
        .execute(admin)
        .await
        .unwrap();
}

async fn portfolio(admin: &PgPool, owner: Uuid, shared_with: Uuid) -> Uuid {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO portfolios (owner_id, envelope, name) VALUES ($1, 'PEA', 'Long term') RETURNING id",
    )
    .bind(owner)
    .fetch_one(admin)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO portfolio_shares (portfolio_id, circle_id, owner_id) VALUES ($1, $2, $3)",
    )
    .bind(id)
    .bind(shared_with)
    .bind(owner)
    .execute(admin)
    .await
    .unwrap();
    // A dividend: the only sealed field it needs is the cash amount.
    sqlx::query(
        "INSERT INTO ledger_entries
            (portfolio_id, owner_id, entry_kind, isin, currency, key_version, cash_amount_enc,
             occurred_at, source)
         VALUES ($1, $2, 'dividend', 'FR0000121014', 'EUR', 1, $3, now() - interval '1 day', 'manual')",
    )
    .bind(id)
    .bind(owner)
    .bind(fake_sealed_value())
    .execute(admin)
    .await
    .unwrap();
    id
}

/// Has the shape of a `pfl_crypto` wrapped key (format 1, master key version 1). Its
/// content is irrelevant here: these tests are about who may read the row.
pub fn fake_wrapped_key() -> Vec<u8> {
    let mut bytes = vec![0x5a; 62];
    bytes[0] = 1;
    bytes[1] = 1;
    bytes
}

/// Has the shape of a `pfl_crypto` sealed value (format 1, key version 1).
pub fn fake_sealed_value() -> Vec<u8> {
    let mut bytes = vec![0x5a; 40];
    bytes[0] = 1;
    bytes[1] = 1;
    bytes
}

/// The SQLSTATE of a database error, or "" for any other error.
pub fn sqlstate(error: &sqlx::Error) -> String {
    error
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .map_or_else(String::new, std::borrow::Cow::into_owned)
}

/// Runs one statement as `user` (in its own transaction) and returns the row count it
/// reports: rows returned for a query, rows affected otherwise.
pub async fn count_as(pool: &PgPool, user: Uuid, sql: &str) -> Result<i64, sqlx::Error> {
    let mut tx = pfl_db::rls::begin_as(pool, UserId::new(user)).await?;
    let result = count_on(&mut tx, sql).await;
    tx.rollback().await?;
    result
}

/// `SELECT count(*) FROM (<sql>)` for queries, rows affected for anything else.
pub async fn count_on(conn: &mut PgConnection, sql: &str) -> Result<i64, sqlx::Error> {
    if sql.trim_start().to_uppercase().starts_with("SELECT") {
        sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) FROM ({sql}) AS q")))
            .fetch_one(conn)
            .await
    } else {
        let affected = sqlx::query(AssertSqlSafe(sql.to_owned()))
            .execute(conn)
            .await?
            .rows_affected();
        Ok(i64::try_from(affected).unwrap())
    }
}
