//! The schema's safety rules, checked against a real Postgres.
//!
//! Each `#[sqlx::test]` gets a fresh database, which `TestDb::new` migrates as
//! `pfl_migrator`, exactly like the `migrate` job. Fixtures and assertions here go through
//! the superuser pool: these tests are about constraints, not access rules (see `rls.rs`).
//! They need `DATABASE_URL` pointing at a throwaway Postgres (`just test-db`, see
//! `services/README.md`).

// Test helpers outside `#[test]` functions are still test code.
#![allow(clippy::unwrap_used)]

use pfl_crypto::{DataKey, FieldContext, KeyVersion, MasterKey};
use pfl_db::APPEND_ONLY_VIOLATION;
use pfl_db::outbox::{NewJob, enqueue};
use pfl_db::testing::TestDb;
use sqlx::PgPool;
use uuid::Uuid;

const CHECK_VIOLATION: &str = "23514";
const FOREIGN_KEY_VIOLATION: &str = "23503";
const UNIQUE_VIOLATION: &str = "23505";

fn sqlstate(error: &sqlx::Error) -> String {
    error
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .map_or_else(String::new, std::borrow::Cow::into_owned)
}

async fn insert_user(pool: &PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO users (email, display_name) VALUES ($1, $2) RETURNING id")
        .bind(format!("{}@example.test", name.to_lowercase()))
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn insert_portfolio(pool: &PgPool, owner: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO portfolios (owner_id, envelope, name) VALUES ($1, 'PEA', 'Long term') RETURNING id",
    )
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A ledger row about to be written, with every amount sealed for its own row.
struct Entry {
    id: Uuid,
    portfolio: Uuid,
    owner: Uuid,
    kind: &'static str,
    quantity: Vec<u8>,
    price: Vec<u8>,
    corrects: Option<Uuid>,
}

impl Entry {
    fn buy(dek: &DataKey, portfolio: Uuid, owner: Uuid) -> Self {
        let id = Uuid::new_v4();
        let seal = |column: &str, value: &str| {
            dek.encrypt(
                value.as_bytes(),
                &FieldContext {
                    owner,
                    table: "ledger_entries",
                    column,
                    row: id,
                },
            )
            .unwrap()
        };
        Self {
            id,
            portfolio,
            owner,
            kind: "buy",
            quantity: seal("quantity_enc", "10"),
            price: seal("price_enc", "712.40"),
            corrects: None,
        }
    }

    async fn insert(&self, pool: &PgPool) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO ledger_entries
                (id, portfolio_id, owner_id, entry_kind, isin, ticker, currency, key_version,
                 quantity_enc, price_enc, occurred_at, source, corrects_entry_id)
             VALUES ($1, $2, $3, $4, 'FR0000121014', 'MC', 'EUR', 1, $5, $6, now() - interval '1 day', 'manual', $7)",
        )
        .bind(self.id)
        .bind(self.portfolio)
        .bind(self.owner)
        .bind(self.kind)
        .bind(&self.quantity)
        .bind(&self.price)
        .bind(self.corrects)
        .execute(pool)
        .await
        .map(|_| ())
    }
}

#[sqlx::test(migrations = false)]
async fn migrations_create_every_table(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables
         WHERE table_schema = 'public' AND table_name NOT LIKE '\\_sqlx%' ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        tables,
        [
            "circle_invites",
            "circle_members",
            "circles",
            "enrollment_tokens",
            "join_requests",
            "ledger_entries",
            "magic_link_tokens",
            "outbox",
            "portfolio_shares",
            "portfolios",
            "recovery_codes",
            "sessions",
            "totp_secrets",
            "user_keys",
            "users",
            "webauthn_challenges",
            "webauthn_credentials",
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn ledger_refuses_update_delete_and_truncate(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    let camille = insert_user(&pool, "Camille").await;
    let portfolio = insert_portfolio(&pool, camille).await;
    let dek = DataKey::generate(KeyVersion::INITIAL);
    let entry = Entry::buy(&dek, portfolio, camille);
    entry.insert(&pool).await.unwrap();

    for statement in [
        "UPDATE ledger_entries SET ticker = 'XX' WHERE id = $1",
        "DELETE FROM ledger_entries WHERE id = $1",
    ] {
        let error = sqlx::query(statement)
            .bind(entry.id)
            .execute(&pool)
            .await
            .unwrap_err();
        assert_eq!(sqlstate(&error), APPEND_ONLY_VIOLATION, "{statement}");
    }
    let error = sqlx::query("TRUNCATE ledger_entries")
        .execute(&pool)
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&error), APPEND_ONLY_VIOLATION);

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM ledger_entries")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrations = false)]
async fn ledger_rejects_plaintext_amounts(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    let camille = insert_user(&pool, "Camille").await;
    let portfolio = insert_portfolio(&pool, camille).await;
    let dek = DataKey::generate(KeyVersion::INITIAL);
    let mut entry = Entry::buy(&dek, portfolio, camille);
    entry.quantity = b"12.5".to_vec();

    let error = entry.insert(&pool).await.unwrap_err();
    assert_eq!(sqlstate(&error), CHECK_VIOLATION);
}

#[sqlx::test(migrations = false)]
async fn ledger_entry_owner_must_own_the_portfolio(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    let camille = insert_user(&pool, "Camille").await;
    let hugo = insert_user(&pool, "Hugo").await;
    let portfolio = insert_portfolio(&pool, camille).await;
    let dek = DataKey::generate(KeyVersion::INITIAL);

    let error = Entry::buy(&dek, portfolio, hugo)
        .insert(&pool)
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&error), FOREIGN_KEY_VIOLATION);
}

#[sqlx::test(migrations = false)]
async fn ledger_rejects_entries_in_the_future(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    let camille = insert_user(&pool, "Camille").await;
    let portfolio = insert_portfolio(&pool, camille).await;
    let dek = DataKey::generate(KeyVersion::INITIAL);
    let entry = Entry::buy(&dek, portfolio, camille);

    let error = sqlx::query(
        "INSERT INTO ledger_entries
            (id, portfolio_id, owner_id, entry_kind, isin, currency, key_version,
             quantity_enc, price_enc, occurred_at, source)
         VALUES ($1, $2, $3, 'buy', 'FR0000121014', 'EUR', 1, $4, $5, now() + interval '1 hour', 'manual')",
    )
    .bind(entry.id)
    .bind(portfolio)
    .bind(camille)
    .bind(&entry.quantity)
    .bind(&entry.price)
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(sqlstate(&error), CHECK_VIOLATION);
}

#[sqlx::test(migrations = false)]
async fn corrections_form_a_chain_inside_one_portfolio(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    let camille = insert_user(&pool, "Camille").await;
    let portfolio = insert_portfolio(&pool, camille).await;
    let other_portfolio = insert_portfolio(&pool, camille).await;
    let dek = DataKey::generate(KeyVersion::INITIAL);
    let original = Entry::buy(&dek, portfolio, camille);
    original.insert(&pool).await.unwrap();

    // A correction must say what it corrects, and a plain entry must not.
    let mut unlinked = Entry::buy(&dek, portfolio, camille);
    unlinked.kind = "correction";
    assert_eq!(
        sqlstate(&unlinked.insert(&pool).await.unwrap_err()),
        CHECK_VIOLATION
    );
    let mut linked_buy = Entry::buy(&dek, portfolio, camille);
    linked_buy.corrects = Some(original.id);
    assert_eq!(
        sqlstate(&linked_buy.insert(&pool).await.unwrap_err()),
        CHECK_VIOLATION
    );

    // A correction cannot reach into another portfolio.
    let mut cross = Entry::buy(&dek, other_portfolio, camille);
    cross.kind = "correction";
    cross.corrects = Some(original.id);
    assert_eq!(
        sqlstate(&cross.insert(&pool).await.unwrap_err()),
        FOREIGN_KEY_VIOLATION
    );

    // The first correction is accepted; a second one of the same entry is not.
    let mut first = Entry::buy(&dek, portfolio, camille);
    first.kind = "correction";
    first.corrects = Some(original.id);
    first.insert(&pool).await.unwrap();
    let mut second = Entry::buy(&dek, portfolio, camille);
    second.kind = "correction";
    second.corrects = Some(original.id);
    assert_eq!(
        sqlstate(&second.insert(&pool).await.unwrap_err()),
        UNIQUE_VIOLATION
    );
}

#[sqlx::test(migrations = false)]
async fn deleting_the_wrapped_key_shreds_the_amounts(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    let master = MasterKey::generate(KeyVersion::INITIAL);
    let camille = insert_user(&pool, "Camille").await;
    let portfolio = insert_portfolio(&pool, camille).await;

    let dek = DataKey::generate(KeyVersion::INITIAL);
    let wrapped = master.wrap(&dek, camille).unwrap();
    sqlx::query(
        "INSERT INTO user_keys (user_id, key_version, master_key_version, wrapped_dek) VALUES ($1, 1, 1, $2)",
    )
    .bind(camille)
    .bind(wrapped.as_bytes())
    .execute(&pool)
    .await
    .unwrap();
    let entry = Entry::buy(&dek, portfolio, camille);
    entry.insert(&pool).await.unwrap();
    drop(dek);

    let load_key = || async {
        sqlx::query_scalar::<_, Vec<u8>>(
            "SELECT wrapped_dek FROM user_keys WHERE user_id = $1 AND key_version = 1",
        )
        .bind(camille)
        .fetch_optional(&pool)
        .await
        .unwrap()
    };
    let context = FieldContext {
        owner: camille,
        table: "ledger_entries",
        column: "quantity_enc",
        row: entry.id,
    };
    let stored: Vec<u8> =
        sqlx::query_scalar("SELECT quantity_enc FROM ledger_entries WHERE id = $1")
            .bind(entry.id)
            .fetch_one(&pool)
            .await
            .unwrap();

    // Before shredding, the master key opens the stored key, which opens the amount.
    let key = master
        .unwrap(&load_key().await.unwrap(), camille, KeyVersion::INITIAL)
        .unwrap();
    assert_eq!(key.decrypt(&stored, &context).unwrap().as_slice(), b"10");
    drop(key);

    // Account deletion: the wrapped key row goes. The ledger row stays, unreadable.
    sqlx::query("DELETE FROM user_keys WHERE user_id = $1")
        .bind(camille)
        .execute(&pool)
        .await
        .unwrap();
    assert!(load_key().await.is_none());
    let replacement = DataKey::generate(KeyVersion::INITIAL);
    assert!(replacement.decrypt(&stored, &context).is_err());
}

#[sqlx::test(migrations = false)]
async fn wrapped_key_header_must_match_its_master_key_version(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    let camille = insert_user(&pool, "Camille").await;
    let master = MasterKey::generate(KeyVersion::INITIAL);
    let wrapped = master
        .wrap(&DataKey::generate(KeyVersion::INITIAL), camille)
        .unwrap();
    let error = sqlx::query(
        "INSERT INTO user_keys (user_id, key_version, master_key_version, wrapped_dek) VALUES ($1, 1, 2, $2)",
    )
    .bind(camille)
    .bind(wrapped.as_bytes())
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(sqlstate(&error), CHECK_VIOLATION);
}

#[sqlx::test(migrations = false)]
async fn emails_are_unique_whatever_the_case(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    insert_user(&pool, "Camille").await;
    let error = sqlx::query(
        "INSERT INTO users (email, display_name) VALUES ('CAMILLE@example.test', 'Other')",
    )
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(sqlstate(&error), UNIQUE_VIOLATION);
}

#[sqlx::test(migrations = false)]
async fn only_members_can_share_and_leaving_withdraws_the_share(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    let camille = insert_user(&pool, "Camille").await;
    let portfolio = insert_portfolio(&pool, camille).await;
    let circle: Uuid =
        sqlx::query_scalar("INSERT INTO circles (name) VALUES ('Lunch club') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    let share = || {
        sqlx::query(
            "INSERT INTO portfolio_shares (portfolio_id, circle_id, owner_id) VALUES ($1, $2, $3)",
        )
        .bind(portfolio)
        .bind(circle)
        .bind(camille)
        .execute(&pool)
    };

    assert_eq!(sqlstate(&share().await.unwrap_err()), FOREIGN_KEY_VIOLATION);

    sqlx::query("INSERT INTO circle_members (circle_id, user_id, role) VALUES ($1, $2, 'admin')")
        .bind(circle)
        .bind(camille)
        .execute(&pool)
        .await
        .unwrap();
    share().await.unwrap();

    sqlx::query("DELETE FROM circle_members WHERE circle_id = $1 AND user_id = $2")
        .bind(circle)
        .bind(camille)
        .execute(&pool)
        .await
        .unwrap();
    let shares: i64 = sqlx::query_scalar("SELECT count(*) FROM portfolio_shares")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(shares, 0);
}

#[sqlx::test(migrations = false)]
async fn outbox_enqueue_is_idempotent(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    let job = NewJob {
        topic: "trade.published",
        idempotency_key: "trade.published:0001",
        payload: serde_json::json!({ "entry_id": Uuid::new_v4() }),
        trace_context: None,
        scrub_keys: &[],
    };
    let mut tx = pool.begin().await.unwrap();
    let first = enqueue(&mut *tx, &job).await.unwrap();
    let second = enqueue(&mut *tx, &job).await.unwrap();
    tx.commit().await.unwrap();

    assert!(first.is_some());
    assert!(
        second.is_none(),
        "a duplicate idempotency key must not enqueue twice"
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrations = false)]
async fn outbox_job_vanishes_with_a_rolled_back_transaction(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    let job = NewJob {
        topic: "trade.published",
        idempotency_key: "trade.published:rolled-back",
        payload: serde_json::json!({}),
        trace_context: None,
        scrub_keys: &[],
    };
    let mut tx = pool.begin().await.unwrap();
    enqueue(&mut *tx, &job).await.unwrap();
    tx.rollback().await.unwrap();

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test(migrations = false)]
async fn outbox_rejects_malformed_jobs(pool: PgPool) {
    let pool = TestDb::new(pool).await.admin;
    for (topic, payload) in [
        ("Trade Published", serde_json::json!({})),
        ("trade", serde_json::json!({})),
        ("trade.published", serde_json::json!([1, 2])),
    ] {
        let job = NewJob {
            topic,
            idempotency_key: "k",
            payload,
            trace_context: None,
            scrub_keys: &[],
        };
        let error = enqueue(&pool, &job).await.unwrap_err();
        assert_eq!(sqlstate(&error), CHECK_VIOLATION, "{topic}");
    }
}
