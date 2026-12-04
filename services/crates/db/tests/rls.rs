//! Row-level security, tested the way the api meets it: logged in as `pfl_api`, never as
//! a superuser (ADR-0025). Expectations are written out from the fixture in
//! `common/mod.rs`, never computed from the policies.

#![allow(clippy::unwrap_used)]

mod common;

use common::{INSUFFICIENT_PRIVILEGE, World, count_as, count_on, sqlstate};
use pfl_db::APPEND_ONLY_VIOLATION;
use pfl_db::UserId;
use pfl_db::rls::{begin_as, with_user};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

/// Every table, and whether it is under forced RLS. A new table fails
/// `every_table_is_listed_and_forced_rls_covers_user_data` until it is added here.
const TABLES: &[(&str, bool)] = &[
    ("circle_invites", true),
    ("circle_members", true),
    ("circles", true),
    ("enrollment_tokens", true),
    ("join_requests", true),
    ("ledger_entries", true),
    ("magic_link_tokens", true),
    // The job queue: no user rows, ids only; the api can only append to it.
    ("outbox", false),
    ("portfolio_shares", true),
    ("portfolios", true),
    ("recovery_codes", true),
    ("sessions", true),
    ("totp_secrets", true),
    ("user_keys", true),
    ("users", true),
    ("webauthn_challenges", true),
    ("webauthn_credentials", true),
];

#[sqlx::test(migrations = false)]
async fn every_table_is_listed_and_forced_rls_covers_user_data(pool: PgPool) {
    let world = World::new(pool).await;
    let rows: Vec<(String, bool, bool, i64)> = sqlx::query_as(
        "SELECT c.relname::text, c.relrowsecurity, c.relforcerowsecurity,
                (SELECT count(*) FROM pg_policies p
                 WHERE p.schemaname = 'public' AND p.tablename = c.relname)
         FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = 'public' AND c.relkind = 'r' AND c.relname NOT LIKE '\\_sqlx%'
         ORDER BY 1",
    )
    .fetch_all(world.admin())
    .await
    .unwrap();

    let listed: Vec<&str> = TABLES.iter().map(|(name, _)| *name).collect();
    let found: Vec<&str> = rows.iter().map(|(name, ..)| name.as_str()).collect();
    assert_eq!(found, listed, "a table is missing from TABLES (or gone)");
    for ((name, enabled, forced, policies), (_, expected)) in rows.iter().zip(TABLES) {
        assert_eq!(*enabled, *expected, "{name}: ENABLE ROW LEVEL SECURITY");
        assert_eq!(*forced, *expected, "{name}: FORCE ROW LEVEL SECURITY");
        assert_eq!(*policies > 0, *expected, "{name}: policies");
    }
}

#[sqlx::test(migrations = false)]
async fn the_services_own_nothing_and_never_bypass_rls(pool: PgPool) {
    let world = World::new(pool).await;
    let roles: Vec<(String, bool, bool)> = sqlx::query_as(
        "SELECT rolname::text, rolsuper, rolbypassrls FROM pg_roles
         WHERE rolname IN ('pfl_api', 'pfl_worker', 'pfl_migrator') ORDER BY 1",
    )
    .fetch_all(world.admin())
    .await
    .unwrap();
    assert_eq!(
        roles,
        [
            ("pfl_api".to_owned(), false, false),
            ("pfl_migrator".to_owned(), false, true),
            ("pfl_worker".to_owned(), false, false),
        ]
    );

    let owners: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT pg_get_userbyid(c.relowner)::text
         FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = 'public'
         UNION
         SELECT DISTINCT pg_get_userbyid(p.proowner)::text
         FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
         WHERE n.nspname = 'public'",
    )
    .fetch_all(world.admin())
    .await
    .unwrap();
    assert_eq!(owners, ["pfl_migrator"]);
}

#[sqlx::test(migrations = false)]
async fn without_a_user_every_table_is_empty(pool: PgPool) {
    let world = World::new(pool).await;
    // The fixture filled every one of these tables.
    for table in [
        "users",
        "user_keys",
        "sessions",
        "circles",
        "circle_members",
        "circle_invites",
        "join_requests",
        "portfolios",
        "portfolio_shares",
        "ledger_entries",
    ] {
        let mut tx = world.api().begin().await.unwrap();
        let seen = count_on(&mut tx, &format!("SELECT 1 FROM {table}"))
            .await
            .unwrap();
        assert_eq!(seen, 0, "{table} without app.user_id");
    }
    // Write-only for the api: not even readable.
    let mut tx = world.api().begin().await.unwrap();
    let error = count_on(&mut tx, "SELECT 1 FROM magic_link_tokens")
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&error), INSUFFICIENT_PRIVILEGE);
}

#[sqlx::test(migrations = false)]
async fn a_user_cannot_read_another_circle(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();
    let (alice, bravo) = (world.alice, world.bravo);

    let names: Vec<String> = in_tx(api, alice, "SELECT name FROM circles ORDER BY name").await;
    assert_eq!(names, ["Alpha"]);

    for sql in [
        format!("SELECT 1 FROM circles WHERE id = '{bravo}'"),
        format!("SELECT 1 FROM circle_members WHERE circle_id = '{bravo}'"),
        format!("SELECT 1 FROM join_requests WHERE circle_id = '{bravo}'"),
        format!("SELECT 1 FROM circle_invites WHERE circle_id = '{bravo}'"),
        format!("SELECT 1 FROM portfolio_shares WHERE circle_id = '{bravo}'"),
        format!(
            "SELECT 1 FROM portfolios WHERE id = '{}'",
            world.bob_portfolio
        ),
        format!(
            "SELECT 1 FROM ledger_entries WHERE portfolio_id = '{}'",
            world.bob_portfolio
        ),
    ] {
        assert_eq!(count_as(api, alice, &sql).await.unwrap(), 0, "{sql}");
    }

    // Alice sees her own circle's members: herself and Carol.
    let members = count_as(
        api,
        alice,
        &format!(
            "SELECT 1 FROM circle_members WHERE circle_id = '{}'",
            world.alpha
        ),
    )
    .await
    .unwrap();
    assert_eq!(members, 2);
}

#[sqlx::test(migrations = false)]
async fn admin_only_rows_stay_hidden_from_members(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();

    // Bob administers Bravo: he sees its live invite and Carol's request.
    assert_eq!(
        count_as(api, world.bob, "SELECT 1 FROM circle_invites")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        count_as(api, world.bob, "SELECT 1 FROM join_requests")
            .await
            .unwrap(),
        1
    );
    // Carol is a plain member of Alpha: no invite. She sees her own request, nothing else.
    assert_eq!(
        count_as(api, world.carol, "SELECT 1 FROM circle_invites")
            .await
            .unwrap(),
        0
    );
    let mine: Vec<Uuid> = in_tx(api, world.carol, "SELECT id FROM join_requests").await;
    assert_eq!(mine, [world.carol_request]);
    // Alice administers Alpha, which has no request: Carol's request to Bravo is not hers.
    assert_eq!(
        count_as(api, world.alice, "SELECT 1 FROM join_requests")
            .await
            .unwrap(),
        0
    );
}

#[sqlx::test(migrations = false)]
async fn people_see_themselves_and_their_circles_only(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();

    let names = |user| in_tx::<String>(api, user, "SELECT display_name FROM users ORDER BY 1");
    assert_eq!(names(world.alice).await, ["Alice", "Carol"]);
    assert_eq!(names(world.bob).await, ["Bob"]);
    assert_eq!(names(world.carol).await, ["Alice", "Carol"]);
    assert_eq!(names(world.dave).await, ["Dave"]);

    // Sign-in material and data keys: strictly one's own.
    for table in ["sessions", "user_keys"] {
        let owners: Vec<Uuid> =
            in_tx(api, world.alice, &format!("SELECT user_id FROM {table}")).await;
        assert_eq!(owners, [world.alice], "{table}");
    }
}

#[sqlx::test(migrations = false)]
async fn circle_members_see_shared_portfolios_but_not_the_owners_key(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();

    let visible: Vec<Uuid> = in_tx(api, world.carol, "SELECT id FROM portfolios").await;
    assert_eq!(visible, [world.alice_portfolio]);
    assert_eq!(
        count_as(api, world.carol, "SELECT 1 FROM ledger_entries")
            .await
            .unwrap(),
        1
    );
    // The entry's amounts stay sealed: Carol can't load Alice's data key.
    let keys = count_as(
        api,
        world.carol,
        &format!("SELECT 1 FROM user_keys WHERE user_id = '{}'", world.alice),
    )
    .await
    .unwrap();
    assert_eq!(keys, 0);
}

#[sqlx::test(migrations = false)]
async fn writes_outside_ones_circles_are_refused(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();
    let (alice, carol, bravo, alpha) = (world.alice, world.carol, world.bravo, world.alpha);

    // Updates and deletes on rows a user cannot see touch nothing.
    for sql in [
        format!("UPDATE circles SET name = 'Mine' WHERE id = '{bravo}'"),
        format!("DELETE FROM circle_members WHERE circle_id = '{bravo}'"),
        format!(
            "UPDATE join_requests SET status = 'rejected', decided_at = now() WHERE circle_id = '{bravo}'"
        ),
        format!("UPDATE circle_invites SET revoked_at = now() WHERE circle_id = '{bravo}'"),
        format!("DELETE FROM sessions WHERE user_id = '{}'", world.bob),
    ] {
        assert_eq!(count_as(api, alice, &sql).await.unwrap(), 0, "{sql}");
    }
    // A plain member can't act as an admin of their own circle either.
    for sql in [
        format!("UPDATE circles SET name = 'Mine' WHERE id = '{alpha}'"),
        format!("UPDATE circle_members SET role = 'admin' WHERE circle_id = '{alpha}'"),
        format!("DELETE FROM circle_members WHERE circle_id = '{alpha}' AND user_id = '{alice}'"),
    ] {
        assert_eq!(count_as(api, carol, &sql).await.unwrap(), 0, "{sql}");
    }

    // Inserts that would move a row into someone else's circle are errors.
    for (user, sql) in [
        (
            alice,
            format!(
                "INSERT INTO circle_members (circle_id, user_id, role) VALUES ('{bravo}', '{alice}', 'member')"
            ),
        ),
        // Dave has no approved request: an admin can't just add him.
        (
            alice,
            format!(
                "INSERT INTO circle_members (circle_id, user_id, role) VALUES ('{alpha}', '{}', 'member')",
                world.dave
            ),
        ),
        (
            alice,
            format!(
                "INSERT INTO circle_invites (circle_id, token_hash, created_by, expires_at) VALUES ('{bravo}', '\\x{}', '{alice}', now() + interval '1 day')",
                "ab".repeat(32)
            ),
        ),
        (
            alice,
            format!(
                "INSERT INTO sessions (user_id, token_hash, stage, expires_at, authenticated_at) VALUES ('{}', '\\x{}', 'active', now() + interval '1 day', now())",
                world.bob,
                "cd".repeat(32)
            ),
        ),
        (
            alice,
            format!(
                "INSERT INTO users (id, email, display_name) VALUES ('{}', 'eve@example.test', 'Eve')",
                Uuid::new_v4()
            ),
        ),
    ] {
        let error = count_as(api, user, &sql).await.unwrap_err();
        assert_eq!(sqlstate(&error), INSUFFICIENT_PRIVILEGE, "{sql}");
        assert!(
            error.to_string().contains("row-level security"),
            "{sql}: {error}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn only_an_approved_request_or_founding_makes_a_member(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();
    let (bob, carol, bravo, dave) = (world.bob, world.carol, world.bravo, world.dave);

    // Bob approves Carol's request, then adds her: accepted. As an admin: refused.
    let mut tx = begin_as(api, UserId::new(bob)).await.unwrap();
    let approved = count_on(
        &mut tx,
        &format!(
            "UPDATE join_requests SET status = 'approved', decided_at = now(), decided_by = '{bob}'
             WHERE id = '{}'",
            world.carol_request
        ),
    )
    .await
    .unwrap();
    assert_eq!(approved, 1);
    let as_admin = count_on(
        &mut tx,
        &format!("INSERT INTO circle_members (circle_id, user_id, role) VALUES ('{bravo}', '{carol}', 'admin')"),
    )
    .await;
    assert_eq!(sqlstate(&as_admin.unwrap_err()), INSUFFICIENT_PRIVILEGE);
    tx.rollback().await.unwrap();

    let mut tx = begin_as(api, UserId::new(bob)).await.unwrap();
    for sql in [
        format!(
            "UPDATE join_requests SET status = 'approved', decided_at = now(), decided_by = '{bob}'
             WHERE id = '{}'",
            world.carol_request
        ),
        format!(
            "INSERT INTO circle_members (circle_id, user_id, role) VALUES ('{bravo}', '{carol}', 'member')"
        ),
    ] {
        assert_eq!(count_on(&mut tx, &sql).await.unwrap(), 1, "{sql}");
    }
    tx.commit().await.unwrap();

    // Dave founds a circle: he creates it, then becomes its first admin.
    let founded = Uuid::new_v4();
    with_user(api, UserId::new(dave), |tx| {
        Box::pin(async move {
            for sql in [
                format!("INSERT INTO circles (id, name, created_by) VALUES ('{founded}', 'Delta', '{dave}')"),
                format!("INSERT INTO circle_members (circle_id, user_id, role) VALUES ('{founded}', '{dave}', 'admin')"),
            ] {
                assert_eq!(count_on(tx, &sql).await?, 1, "{sql}");
            }
            Ok::<_, sqlx::Error>(())
        })
    })
    .await
    .unwrap();
    // Founding works once: Carol can't make herself admin of Dave's circle.
    let error = count_as(
        api,
        carol,
        &format!("INSERT INTO circle_members (circle_id, user_id, role) VALUES ('{founded}', '{carol}', 'admin')"),
    )
    .await
    .unwrap_err();
    assert_eq!(sqlstate(&error), INSUFFICIENT_PRIVILEGE);
}

#[sqlx::test(migrations = false)]
async fn the_ledger_refuses_update_and_delete_even_with_grants(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();
    let alice = world.alice;
    let update = "UPDATE ledger_entries SET ticker = 'XX'";
    let delete = "DELETE FROM ledger_entries";

    // 1. No grant: permission denied.
    for sql in [update, delete, "TRUNCATE ledger_entries"] {
        let error = count_as(api, alice, sql).await.unwrap_err();
        assert_eq!(sqlstate(&error), INSUFFICIENT_PRIVILEGE, "{sql}");
        assert!(
            error.to_string().contains("permission denied"),
            "{sql}: {error}"
        );
    }

    // 2. Someone grants them anyway: no policy allows it, nothing is touched.
    sqlx::query("GRANT UPDATE, DELETE ON ledger_entries TO pfl_api")
        .execute(world.admin())
        .await
        .unwrap();
    for sql in [update, delete] {
        assert_eq!(count_as(api, alice, sql).await.unwrap(), 0, "{sql}");
    }

    // 3. And a permissive policy too: the append-only trigger still refuses.
    sqlx::query("CREATE POLICY careless ON ledger_entries FOR ALL USING (true) WITH CHECK (true)")
        .execute(world.admin())
        .await
        .unwrap();
    for sql in [update, delete] {
        let error = count_as(api, alice, sql).await.unwrap_err();
        assert_eq!(sqlstate(&error), APPEND_ONLY_VIOLATION, "{sql}");
    }
    let entries: i64 = sqlx::query_scalar("SELECT count(*) FROM ledger_entries")
        .fetch_one(world.admin())
        .await
        .unwrap();
    assert_eq!(entries, 2);
}

#[sqlx::test(migrations = false)]
async fn the_user_setting_never_outlives_its_transaction(pool: PgPool) {
    let world = World::new(pool).await;
    // One connection, so the next transaction reuses the very same session.
    let single = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(world.api().connect_options().as_ref().clone())
        .await
        .unwrap();

    let seen = with_user(&single, UserId::new(world.alice), |tx| {
        Box::pin(async move { count_on(tx, "SELECT 1 FROM sessions").await })
    })
    .await
    .unwrap();
    assert_eq!(seen, 1);

    let mut tx = single.begin().await.unwrap();
    let setting: Option<String> = sqlx::query_scalar("SELECT current_setting('app.user_id', true)")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(
        setting.as_deref(),
        Some(""),
        "set, then reset with the transaction"
    );
    assert_eq!(
        count_on(&mut tx, "SELECT 1 FROM sessions").await.unwrap(),
        0
    );
    tx.rollback().await.unwrap();

    // A failed closure rolls back its writes.
    let result: Result<(), sqlx::Error> = with_user(&single, UserId::new(world.alice), |tx| {
        Box::pin(async move {
            count_on(tx, "DELETE FROM sessions").await?;
            Err(sqlx::Error::RowNotFound)
        })
    })
    .await;
    assert!(result.is_err());
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(world.admin())
        .await
        .unwrap();
    assert_eq!(sessions, 4);
}

#[sqlx::test(migrations = false)]
async fn the_services_cannot_change_the_schema(pool: PgPool) {
    let world = World::new(pool).await;
    for pool in [&world.db.api, &world.db.worker] {
        for sql in [
            "CREATE TABLE shadow (id int)",
            "CREATE TEMPORARY TABLE shadow (id int)",
            "ALTER TABLE users DISABLE ROW LEVEL SECURITY",
            "DROP POLICY users_select ON users",
            "SELECT count(*) FROM _sqlx_migrations",
        ] {
            let error = sqlx::query(sql).execute(pool).await.unwrap_err();
            assert_eq!(sqlstate(&error), INSUFFICIENT_PRIVILEGE, "{sql}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_api_appends_to_the_outbox_and_the_worker_processes_it(pool: PgPool) {
    let world = World::new(pool).await;
    let job = pfl_db::outbox::NewJob {
        topic: "trade.published",
        idempotency_key: "trade.published:rls",
        payload: serde_json::json!({ "user_id": world.alice }),
        trace_context: None,
        scrub_keys: &[],
    };
    let first = pfl_db::outbox::enqueue(world.api(), &job).await.unwrap();
    let again = pfl_db::outbox::enqueue(world.api(), &job).await.unwrap();
    assert!(first.is_some());
    assert!(again.is_none());

    for sql in [
        "SELECT payload FROM outbox",
        "UPDATE outbox SET status = 'done', processed_at = now()",
        "DELETE FROM outbox",
    ] {
        let error = sqlx::query(sql).execute(world.api()).await.unwrap_err();
        assert_eq!(sqlstate(&error), INSUFFICIENT_PRIVILEGE, "api: {sql}");
    }
    for sql in [
        "INSERT INTO outbox (topic, idempotency_key) VALUES ('a.b', 'worker')",
        "DELETE FROM outbox",
    ] {
        let error = sqlx::query(sql)
            .execute(&world.db.worker)
            .await
            .unwrap_err();
        assert_eq!(sqlstate(&error), INSUFFICIENT_PRIVILEGE, "worker: {sql}");
    }
    let processed = sqlx::query("UPDATE outbox SET status = 'done', processed_at = now()")
        .execute(&world.db.worker)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(processed, 1);
}

/// Every value of the first column of `sql`, run as `user` in its own transaction.
async fn in_tx<T>(pool: &PgPool, user: Uuid, sql: &str) -> Vec<T>
where
    T: for<'r> sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres> + Send + Unpin,
{
    let mut tx = begin_as(pool, UserId::new(user)).await.unwrap();
    let rows = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_all(&mut *tx)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    rows
}
