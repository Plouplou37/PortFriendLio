//! `api admin create-founder` (ADR-0023) and the circle policy layer, against a database
//! migrated as in production and through the `pfl_api` role.

#![allow(clippy::unwrap_used)]

mod common;

use pfl_api::PublicOrigin;
use pfl_api::admin::{FounderError, create_founder, instructions};
use pfl_api::error::ErrorCode::{Forbidden, NotFound};
use pfl_api::policy::{self, CircleRole};
use pfl_crypto::{KeyVersion, MasterKey};
use pfl_db::rls::begin_as;
use pfl_db::testing::TestDb;
use pfl_db::{Locale, UserId};
use sqlx::PgPool;
use uuid::Uuid;

fn origin() -> PublicOrigin {
    PublicOrigin::from_uri(&http::Uri::from_static("https://localhost:8443")).unwrap()
}

/// The token in an enrollment link.
fn token_of(url: &str) -> String {
    url.split_once("?token=").unwrap().1.to_owned()
}

async fn consume(db: &TestDb, token: &str) -> Option<Uuid> {
    let token = pfl_api::session::Token::parse(token).unwrap();
    sqlx::query_scalar("SELECT auth_consume_enrollment_token($1)")
        .bind(token.hash().as_slice())
        .fetch_one(&db.api)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_founder_gets_an_account_a_data_key_and_a_one_time_link(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let master = MasterKey::generate(KeyVersion::INITIAL);

    let founder = create_founder(
        &db.api,
        &master,
        &origin(),
        "  Camille@Example.test ",
        "Camille",
        Locale::En,
    )
    .await
    .unwrap();
    assert!(!founder.reissued);
    assert!(
        founder
            .link
            .url
            .starts_with("https://localhost:8443/en/auth/enroll?token="),
        "{}",
        founder.link.url
    );
    assert_eq!(token_of(&founder.link.url).len(), 43);
    let text = instructions(&founder, "Camille@Example.test");
    assert!(text.contains(&founder.link.url));
    assert!(text.starts_with("The founder account was created for Camille@Example.test."));
    let expiry = founder.link.expires_at.replace_nanosecond(0).unwrap();
    let expiry = expiry
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    assert!(text.contains(&format!("before {expiry}:")), "{text}");

    // The account, its wrapped data key (which the master key opens), its open link.
    let (email, name, locale): (String, String, String) =
        sqlx::query_as("SELECT email, display_name, locale FROM users WHERE id = $1")
            .bind(founder.user_id.as_uuid())
            .fetch_one(&db.admin)
            .await
            .unwrap();
    assert_eq!(
        (email.as_str(), name.as_str(), locale.as_str()),
        ("Camille@Example.test", "Camille", "en")
    );
    let wrapped: Vec<u8> =
        sqlx::query_scalar("SELECT wrapped_dek FROM user_keys WHERE user_id = $1")
            .bind(founder.user_id.as_uuid())
            .fetch_one(&db.admin)
            .await
            .unwrap();
    assert!(
        master
            .unwrap(&wrapped, founder.user_id.as_uuid(), KeyVersion::INITIAL)
            .is_ok()
    );
    let hours: f64 = sqlx::query_scalar(
        "SELECT extract(epoch FROM expires_at - created_at)::float8 / 3600 FROM enrollment_tokens WHERE user_id = $1",
    )
    .bind(founder.user_id.as_uuid())
    .fetch_one(&db.admin)
    .await
    .unwrap();
    assert!((hours - 24.0).abs() < 0.001, "{hours} hours");

    // The link works once.
    let token = token_of(&founder.link.url);
    assert_eq!(consume(&db, &token).await, Some(founder.user_id.as_uuid()));
    assert_eq!(consume(&db, &token).await, None);
}

#[sqlx::test(migrations = false)]
async fn running_it_again_before_enrollment_replaces_the_link(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let master = MasterKey::generate(KeyVersion::INITIAL);
    let first = create_founder(
        &db.api,
        &master,
        &origin(),
        "camille@example.test",
        "Camille",
        Locale::Fr,
    )
    .await
    .unwrap();
    let second = create_founder(
        &db.api,
        &master,
        &origin(),
        "CAMILLE@example.test",
        "Camille",
        Locale::Fr,
    )
    .await
    .unwrap();
    assert!(second.reissued);
    assert_eq!(second.user_id, first.user_id);
    assert_eq!(
        consume(&db, &token_of(&first.link.url)).await,
        None,
        "the first link is revoked"
    );
    assert_eq!(
        consume(&db, &token_of(&second.link.url)).await,
        Some(first.user_id.as_uuid())
    );
}

#[sqlx::test(migrations = false)]
async fn it_refuses_once_the_founder_enrolled_or_anyone_else_exists(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let master = MasterKey::generate(KeyVersion::INITIAL);
    let founder = create_founder(
        &db.api,
        &master,
        &origin(),
        "camille@example.test",
        "Camille",
        Locale::Fr,
    )
    .await
    .unwrap();

    // Someone else, while the founder exists: never a second account.
    let other = create_founder(
        &db.api,
        &master,
        &origin(),
        "hugo@example.test",
        "Hugo",
        Locale::Fr,
    )
    .await;
    assert!(matches!(other, Err(FounderError::NotEmpty)), "{other:?}");

    // The founder registers a passkey: the command is done for good.
    sqlx::query(
        "INSERT INTO webauthn_credentials (user_id, credential_id, passkey, name)
         VALUES ($1, '\\x01', '{}', 'Phone')",
    )
    .bind(founder.user_id.as_uuid())
    .execute(&db.admin)
    .await
    .unwrap();
    let again = create_founder(
        &db.api,
        &master,
        &origin(),
        "camille@example.test",
        "Camille",
        Locale::Fr,
    )
    .await;
    assert!(
        matches!(again, Err(FounderError::AlreadyEnrolled)),
        "{again:?}"
    );

    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&db.admin)
        .await
        .unwrap();
    assert_eq!(users, 1);
}

#[sqlx::test(migrations = false)]
async fn it_validates_what_the_operator_typed(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let master = MasterKey::generate(KeyVersion::INITIAL);
    for (email, name) in [
        ("not-an-email", "Camille"),
        ("camille@example.test", "  "),
        ("camille@example.test", &"x".repeat(61)),
    ] {
        let result = create_founder(&db.api, &master, &origin(), email, name, Locale::Fr).await;
        assert!(
            matches!(
                result,
                Err(FounderError::InvalidEmail | FounderError::InvalidDisplayName)
            ),
            "{email} / {name}: {result:?}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_policy_layer_answers_404_to_outsiders_and_403_to_plain_members(pool: PgPool) {
    let world = common::World::new(pool).await;
    let check = |user: Uuid| {
        let api = world.db.api.clone();
        let alpha = world.alpha;
        async move {
            let mut tx = begin_as(&api, UserId::new(user)).await.unwrap();
            let role = policy::circle_role(&mut tx, alpha).await.unwrap();
            let member = policy::require_member(&mut tx, alpha)
                .await
                .map_err(|e| e.code());
            let admin = policy::require_admin(&mut tx, alpha)
                .await
                .map_err(|e| e.code());
            (role, member, admin)
        }
    };
    assert_eq!(
        check(world.alice.id).await,
        (Some(CircleRole::Admin), Ok(CircleRole::Admin), Ok(()))
    );
    assert_eq!(
        check(world.carol.id).await,
        (
            Some(CircleRole::Member),
            Ok(CircleRole::Member),
            Err(Forbidden)
        )
    );
    assert_eq!(
        check(world.bob.id).await,
        (None, Err(NotFound), Err(NotFound))
    );
}
