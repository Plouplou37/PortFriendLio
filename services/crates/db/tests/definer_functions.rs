//! The SECURITY DEFINER functions: the only ways through RLS before sign-in (ADR-0025).
//!
//! Each is called as the service role that is allowed to call it, with expectations
//! written out from the fixture in `common/mod.rs`.

#![allow(clippy::unwrap_used)]

mod common;

use common::{INSUFFICIENT_PRIVILEGE, World, sqlstate};
use pfl_db::UserId;
use pfl_db::rls::begin_as;
use sqlx::PgPool;
use uuid::Uuid;

/// Every SECURITY DEFINER function and the only role that may execute it. A new one
/// fails `definer_functions_are_pinned_and_granted_narrowly` until it is listed here.
const DEFINER_FUNCTIONS: &[(&str, &[&str])] = &[
    ("admin_account_count", &["pfl_api"]),
    ("app_can_found_circle", &["pfl_api", "pfl_worker"]),
    ("app_circle_role", &["pfl_api", "pfl_worker"]),
    ("app_schema_version", &["pfl_api", "pfl_worker"]),
    ("app_shares_circle_with", &["pfl_api", "pfl_worker"]),
    ("auth_consume_enrollment_token", &["pfl_api"]),
    ("auth_consume_magic_link", &["pfl_api"]),
    ("auth_find_user_by_email", &["pfl_api"]),
    ("auth_passkeys_for_user", &["pfl_api"]),
    ("auth_purge_expired", &["pfl_worker"]),
    ("auth_resolve_session", &["pfl_api"]),
    ("auth_take_webauthn_challenge", &["pfl_api"]),
    ("auth_verify_join_request", &["pfl_api"]),
    ("invite_preview", &["pfl_api"]),
    ("invite_request_to_join", &["pfl_api"]),
    ("join_request_admin_recipients", &["pfl_api"]),
];

#[sqlx::test(migrations = false)]
async fn definer_functions_are_pinned_and_granted_narrowly(pool: PgPool) {
    let world = World::new(pool).await;
    let rows: Vec<(String, String, Option<Vec<String>>)> = sqlx::query_as(
        "SELECT p.proname::text, pg_get_userbyid(p.proowner)::text, p.proconfig
         FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
         WHERE n.nspname = 'public' AND p.prosecdef
         ORDER BY 1",
    )
    .fetch_all(world.admin())
    .await
    .unwrap();
    let names: Vec<&str> = rows.iter().map(|(name, ..)| name.as_str()).collect();
    let listed: Vec<&str> = DEFINER_FUNCTIONS.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, listed);

    for ((name, owner, config), (_, allowed)) in rows.iter().zip(DEFINER_FUNCTIONS) {
        assert_eq!(owner, "pfl_migrator", "{name}");
        assert_eq!(
            config.as_deref(),
            Some(&["search_path=pg_catalog, public, pg_temp".to_owned()][..]),
            "{name}"
        );
        for role in ["public", "pfl_api", "pfl_worker"] {
            let can: bool = sqlx::query_scalar(
                "SELECT bool_or(has_function_privilege($1, p.oid, 'EXECUTE'))
                 FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
                 WHERE n.nspname = 'public' AND p.proname = $2",
            )
            .bind(role)
            .bind(name)
            .fetch_one(world.admin())
            .await
            .unwrap();
            assert_eq!(can, allowed.contains(&role), "{name} executable by {role}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_session_resolves_until_it_expires_or_idles(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();
    let resolve = |hash: Vec<u8>| async move {
        sqlx::query_as::<_, (Uuid, Uuid, String)>(
            "SELECT session_id, user_id, stage FROM auth_resolve_session($1)",
        )
        .bind(hash)
        .fetch_optional(api)
        .await
        .unwrap()
    };
    let session = |byte: u8, created: &'static str, seen: &'static str, expires: &'static str| {
        let admin = world.admin().clone();
        let alice = world.alice;
        async move {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "INSERT INTO sessions (user_id, token_hash, stage, created_at, last_seen_at, expires_at, authenticated_at)
                 VALUES ($1, $2, 'active', now() - interval '{created}', now() - interval '{seen}',
                         now() + interval '{expires}', now() - interval '{created}')"
            )))
            .bind(alice)
            .bind(vec![byte; 32])
            .execute(&admin)
            .await
            .unwrap();
        }
    };

    // The fixture's session for Alice (token bytes 11).
    let (_, user, stage) = resolve(vec![11; 32]).await.unwrap();
    assert_eq!((user, stage.as_str()), (world.alice, "active"));
    assert!(resolve(vec![99; 32]).await.is_none(), "unknown token");

    session(21, "29 days", "6 days", "1 day").await; // used 6 days ago: still valid
    session(22, "29 days", "8 days", "1 day").await; // idle for 8 days
    session(23, "31 days", "1 hour", "-1 day").await; // past its absolute expiry
    assert!(resolve(vec![21; 32]).await.is_some());
    assert!(resolve(vec![22; 32]).await.is_none());
    assert!(resolve(vec![23; 32]).await.is_none());

    // Seen 6 days ago, now seen again: the idle clock restarts.
    let idle_days: f64 = sqlx::query_scalar(
        "SELECT extract(epoch FROM now() - last_seen_at)::float8 / 86400 FROM sessions WHERE token_hash = $1",
    )
    .bind(vec![21_u8; 32])
    .fetch_one(world.admin())
    .await
    .unwrap();
    assert!(
        idle_days < 0.01,
        "last_seen_at was refreshed ({idle_days} days)"
    );
}

#[sqlx::test(migrations = false)]
async fn accounts_are_found_by_email_whatever_the_case(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();
    let find = |email: &'static str| async move {
        sqlx::query_scalar::<_, Option<Uuid>>("SELECT auth_find_user_by_email($1)")
            .bind(email)
            .fetch_one(api)
            .await
            .unwrap()
    };
    assert_eq!(find("alice@example.test").await, Some(world.alice));
    assert_eq!(find("ALICE@Example.TEST").await, Some(world.alice));
    assert_eq!(find("nobody@example.test").await, None);

    let count: i64 = sqlx::query_scalar("SELECT admin_account_count()")
        .fetch_one(world.api())
        .await
        .unwrap();
    assert_eq!(count, 4);
}

#[sqlx::test(migrations = false)]
async fn an_enrollment_link_works_once_and_only_while_valid(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();
    let admin = world.admin();
    for (byte, user, expires, revoked) in [
        (31_u8, world.dave, "1 hour", false),
        (32, world.carol, "-1 minute", false),
        (33, world.bob, "1 hour", true),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO enrollment_tokens (user_id, token_hash, created_at, expires_at, revoked_at)
             VALUES ($1, $2, now() - interval '2 hours', now() + interval '{expires}',
                     CASE WHEN $3 THEN now() END)"
        )))
        .bind(user)
        .bind(vec![byte; 32])
        .bind(revoked)
        .execute(admin)
        .await
        .unwrap();
    }
    let consume = |byte: u8| async move {
        sqlx::query_scalar::<_, Option<Uuid>>("SELECT auth_consume_enrollment_token($1)")
            .bind(vec![byte; 32])
            .fetch_one(api)
            .await
            .unwrap()
    };
    assert_eq!(consume(31).await, Some(world.dave));
    assert_eq!(consume(31).await, None, "single use");
    assert_eq!(consume(32).await, None, "expired");
    assert_eq!(consume(33).await, None, "revoked");
    assert_eq!(consume(34).await, None, "unknown");
}

#[sqlx::test(migrations = false)]
async fn invite_links_preview_only_what_a_stranger_may_see(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();
    let preview = |byte: u8| async move {
        sqlx::query_as::<_, (String, Option<String>, Option<String>)>(
            "SELECT status, circle_name, inviter_display_name FROM invite_preview($1)",
        )
        .bind(vec![byte; 32])
        .fetch_optional(api)
        .await
        .unwrap()
    };
    assert_eq!(
        preview(1).await,
        Some((
            "valid".to_owned(),
            Some("Alpha".to_owned()),
            Some("Alice".to_owned())
        ))
    );
    assert_eq!(preview(9).await, None, "unknown");

    // Expired: the status only.
    sqlx::query(
        "UPDATE circle_invites SET created_at = now() - interval '8 days', expires_at = now() - interval '1 day'
         WHERE circle_id = $1",
    )
    .bind(world.alpha)
    .execute(world.admin())
    .await
    .unwrap();
    assert_eq!(preview(1).await, Some(("expired".to_owned(), None, None)));

    // Revoked: as if it never existed.
    sqlx::query("UPDATE circle_invites SET revoked_at = now() WHERE circle_id = $1")
        .bind(world.bravo)
        .execute(world.admin())
        .await
        .unwrap();
    assert_eq!(preview(2).await, None);
}

#[sqlx::test(migrations = false)]
async fn asking_to_join_records_one_request_per_email_and_a_magic_link(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();
    let ask = |invite: u8, email: &'static str, magic: u8| async move {
        sqlx::query_as::<_, (Uuid, String)>(
            "SELECT request_id, circle_name
             FROM invite_request_to_join($1, $2, 'Erin', 'en', $3, now() + interval '15 minutes')",
        )
        .bind(vec![invite; 32])
        .bind(email)
        .bind(vec![magic; 32])
        .fetch_optional(api)
        .await
        .unwrap()
    };

    let (first, circle) = ask(1, "erin@example.test", 41).await.unwrap();
    assert_eq!(circle, "Alpha");
    let (again, _) = ask(1, "ERIN@example.test", 42).await.unwrap();
    assert_eq!(again, first, "the open request is reused");
    assert_eq!(
        ask(1, "carol@example.test", 43).await,
        None,
        "already a member"
    );
    assert_eq!(ask(9, "erin@example.test", 44).await, None, "unknown link");

    let (requests, links): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM join_requests WHERE circle_id = $1),
                (SELECT count(*) FROM magic_link_tokens WHERE join_request_id = $2)",
    )
    .bind(world.alpha)
    .bind(first)
    .fetch_one(world.admin())
    .await
    .unwrap();
    assert_eq!((requests, links), (1, 2));
}

/// A row of `auth_consume_magic_link`: purpose, user, join request, email, name, locale.
type Used = (
    String,
    Option<Uuid>,
    Option<Uuid>,
    Option<String>,
    Option<String>,
    Option<String>,
);

#[sqlx::test(migrations = false)]
async fn a_magic_link_says_what_it_was_for_once(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();
    let admin = world.admin();
    // A sign-in link for Alice, an expired one for Bob, and a join request from a
    // newcomer and from Dave (who has an account).
    sqlx::query(
        "INSERT INTO magic_link_tokens (token_hash, purpose, user_id, created_at, expires_at) VALUES
            ($1, 'sign_in', $2, now(), now() + interval '15 minutes'),
            ($3, 'sign_in', $4, now() - interval '20 minutes', now() - interval '5 minutes')",
    )
    .bind(vec![51_u8; 32])
    .bind(world.alice)
    .bind(vec![52_u8; 32])
    .bind(world.bob)
    .execute(admin)
    .await
    .unwrap();
    for (invite_email, magic) in [("frank@example.test", 53_u8), ("DAVE@example.test", 54)] {
        sqlx::query(
            "SELECT * FROM invite_request_to_join($1, $2, 'Someone', 'en', $3, now() + interval '15 minutes')",
        )
        .bind(vec![1_u8; 32])
        .bind(invite_email)
        .bind(vec![magic; 32])
        .execute(world.api())
        .await
        .unwrap();
    }

    let consume = |byte: u8| async move {
        sqlx::query_as::<_, Used>("SELECT * FROM auth_consume_magic_link($1)")
            .bind(vec![byte; 32])
            .fetch_optional(api)
            .await
            .unwrap()
    };

    let (purpose, user, request, email, ..) = consume(51).await.unwrap();
    assert_eq!(
        (purpose.as_str(), user, request, email),
        ("sign_in", Some(world.alice), None, None)
    );
    assert_eq!(consume(51).await, None, "single use");
    assert_eq!(consume(52).await, None, "expired");

    let (purpose, user, request, email, name, locale) = consume(53).await.unwrap();
    assert_eq!(purpose, "join_request");
    assert_eq!(user, None, "a newcomer has no account yet");
    assert!(request.is_some());
    assert_eq!(
        (email.as_deref(), name.as_deref(), locale.as_deref()),
        (Some("frank@example.test"), Some("Someone"), Some("en"))
    );
    let (_, user, ..) = consume(54).await.unwrap();
    assert_eq!(
        user,
        Some(world.dave),
        "an existing account is recognised by email"
    );
}

#[sqlx::test(migrations = false)]
async fn a_join_request_is_verified_by_its_own_email_only(pool: PgPool) {
    let world = World::new(pool).await;
    let api = world.api();
    let request: Uuid = sqlx::query_scalar(
        "SELECT request_id FROM invite_request_to_join($1, 'dave@example.test', 'Dave', 'en', $2, now() + interval '15 minutes')",
    )
    .bind(vec![1_u8; 32])
    .bind(vec![61_u8; 32])
    .fetch_one(world.api())
    .await
    .unwrap();

    let verify = |user: Uuid| async move {
        let mut tx = begin_as(api, UserId::new(user)).await.unwrap();
        let verified: bool = sqlx::query_scalar("SELECT auth_verify_join_request($1)")
            .bind(request)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        let recipients: Vec<String> =
            sqlx::query_scalar("SELECT email FROM join_request_admin_recipients($1)")
                .bind(request)
                .fetch_all(&mut *tx)
                .await
                .unwrap();
        tx.commit().await.unwrap();
        (verified, recipients)
    };
    assert_eq!(
        verify(world.bob).await,
        (false, vec![]),
        "another account's email"
    );
    assert_eq!(
        verify(world.dave).await,
        (true, vec!["alice@example.test".to_owned()]),
        "Alpha's admin is told"
    );
    assert!(!verify(world.dave).await.0, "verified once");
}

#[sqlx::test(migrations = false)]
async fn passkey_ceremonies_and_credentials(pool: PgPool) {
    let world = World::new(pool).await;
    let challenge: Uuid = Uuid::new_v4();
    // Anonymous sign-in ceremonies may be started without a user...
    sqlx::query(
        "INSERT INTO webauthn_challenges (id, purpose, state, expires_at)
         VALUES ($1, 'authentication', '{\"challenge\":\"abc\"}', now() + interval '5 minutes')",
    )
    .bind(challenge)
    .execute(world.api())
    .await
    .unwrap();
    // ...but never a registration.
    let error = sqlx::query(
        "INSERT INTO webauthn_challenges (purpose, state, expires_at)
         VALUES ('registration', '{}', now() + interval '5 minutes')",
    )
    .execute(world.api())
    .await
    .unwrap_err();
    assert_eq!(sqlstate(&error), INSUFFICIENT_PRIVILEGE);

    let take = || async {
        sqlx::query_scalar::<_, Option<serde_json::Value>>(
            "SELECT auth_take_webauthn_challenge($1)",
        )
        .bind(challenge)
        .fetch_one(world.api())
        .await
        .unwrap()
    };
    assert_eq!(
        take().await,
        Some(serde_json::json!({ "challenge": "abc" }))
    );
    assert_eq!(take().await, None, "single use");

    sqlx::query(
        "INSERT INTO webauthn_credentials (user_id, credential_id, passkey, name)
         VALUES ($1, '\\x0102', '{\"cred\":1}', 'Phone')",
    )
    .bind(world.alice)
    .execute(world.admin())
    .await
    .unwrap();
    let keys: Vec<(Vec<u8>, serde_json::Value)> =
        sqlx::query_as("SELECT credential_id, passkey FROM auth_passkeys_for_user($1)")
            .bind(world.alice)
            .fetch_all(world.api())
            .await
            .unwrap();
    assert_eq!(keys, [(vec![1, 2], serde_json::json!({ "cred": 1 }))]);
}

#[sqlx::test(migrations = false)]
async fn the_worker_purges_what_can_never_be_used_again(pool: PgPool) {
    let world = World::new(pool).await;
    sqlx::query(
        "INSERT INTO sessions (user_id, token_hash, stage, created_at, last_seen_at, expires_at, authenticated_at) VALUES
            ($1, $2, 'active', now() - interval '31 days', now() - interval '1 day', now() - interval '1 day', now() - interval '31 days'),
            ($1, $3, 'active', now() - interval '10 days', now() - interval '8 days', now() + interval '20 days', now() - interval '10 days')",
    )
    .bind(world.alice)
    .bind(vec![71_u8; 32])
    .bind(vec![72_u8; 32])
    .execute(world.admin())
    .await
    .unwrap();

    let purged: i64 = sqlx::query_scalar("SELECT auth_purge_expired()")
        .fetch_one(&world.db.worker)
        .await
        .unwrap();
    assert_eq!(purged, 2);
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(world.admin())
        .await
        .unwrap();
    assert_eq!(sessions, 4, "the fixture's live sessions stay");

    let error = sqlx::query("SELECT auth_resolve_session($1)")
        .bind(vec![11_u8; 32])
        .execute(&world.db.worker)
        .await
        .unwrap_err();
    assert_eq!(
        sqlstate(&error),
        INSUFFICIENT_PRIVILEGE,
        "sessions are the api's"
    );
}

#[sqlx::test(migrations = false)]
async fn the_schema_version_is_the_latest_migration(pool: PgPool) {
    let world = World::new(pool).await;
    let version = pfl_db::schema_version(world.api()).await.unwrap();
    assert_eq!(version, Some(pfl_db::latest_migration()));
    assert!(pfl_db::latest_migration() >= 20_261_204_000_005);
}
