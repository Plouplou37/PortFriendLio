//! Sessions as a browser meets them (ADR-0024): the cookie, expiry, revocation, the
//! `Origin` check and step-up re-authentication. Expectations are literal: lifetimes and
//! status codes come from the ADR, not from the code.

#![allow(clippy::unwrap_used)]

mod common;

use common::{Call, World, json, session, set_cookie};
use http::StatusCode;
use pfl_api::session::{self, SessionStage};
use pfl_db::UserId;
use pfl_db::rls::with_user;
use sqlx::PgPool;

const CLEARED: &str = "__Host-pfl_session=; HttpOnly; SameSite=Strict; Secure; Path=/; Max-Age=0";

#[sqlx::test(migrations = false)]
async fn a_new_session_cookie_is_host_only_http_only_secure_and_strict(pool: PgPool) {
    let world = World::new(pool).await;
    let alice = UserId::new(world.alice.id);
    let (active, pending) = with_user(&world.db.api, alice, |tx| {
        Box::pin(async move {
            let active = session::create(tx, alice, SessionStage::Active, Some("Firefox")).await?;
            let pending = session::create(tx, alice, SessionStage::SecondFactor, None).await?;
            Ok::<_, sqlx::Error>((active, pending))
        })
    })
    .await
    .unwrap();

    let cookie = active.set_cookie.to_str().unwrap();
    let token = cookie
        .strip_prefix("__Host-pfl_session=")
        .and_then(|rest| rest.split(';').next())
        .unwrap();
    assert_eq!(token.len(), 43);
    assert_eq!(
        cookie,
        format!(
            "__Host-pfl_session={token}; HttpOnly; SameSite=Strict; Secure; Path=/; Max-Age=2592000"
        )
    );
    assert!(
        pending
            .set_cookie
            .to_str()
            .unwrap()
            .ends_with("; Max-Age=600")
    );

    // The cookie works, and only its hash was stored.
    let response = Call::get("/api/me").session(token).send(&world.state).await;
    assert_eq!(response.status(), StatusCode::OK);
    let stored: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM sessions WHERE id = $1")
        .bind(active.id)
        .fetch_one(world.admin())
        .await
        .unwrap();
    assert_eq!(stored.len(), 32);
    assert_ne!(stored, token.as_bytes());
}

#[sqlx::test(migrations = false)]
async fn me_answers_for_an_active_session_only(pool: PgPool) {
    let world = World::new(pool).await;
    let response = Call::get("/api/me")
        .session(&world.alice.token)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json(response).await;
    assert_eq!(body["id"], world.alice.id.to_string());
    assert_eq!(body["email"], "alice@example.test");
    assert_eq!(body["display_name"], "Alice");
    assert_eq!(body["locale"], "fr");
    assert!(body["authenticated_at"].as_str().unwrap().ends_with('Z'));

    let response = Call::get("/api/me").send(&world.state).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(set_cookie(&response), None, "no cookie sent, none to clear");
    assert_eq!(
        json(response).await,
        serde_json::json!({ "error": "unauthenticated" })
    );

    // A session waiting for its second factor is not signed in, but it is kept.
    let (pending, _) = session(
        world.admin(),
        world.alice.id,
        "second_factor",
        "1 minute",
        "1 minute",
    )
    .await;
    let response = Call::get("/api/me")
        .session(&pending)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(set_cookie(&response), None);
}

#[sqlx::test(migrations = false)]
async fn sessions_end_thirty_days_after_sign_in_or_after_seven_idle_days(pool: PgPool) {
    let world = World::new(pool).await;
    let admin = world.admin();
    let alice = world.alice.id;
    let (fresh, _) = session(admin, alice, "active", "29 days", "6 days").await;
    let (idle, _) = session(admin, alice, "active", "20 days", "8 days").await;
    let (old, _) = session(admin, alice, "active", "30 days 1 minute", "1 minute").await;

    let me = |token: String| {
        let state = world.state.clone();
        async move { Call::get("/api/me").session(&token).send(&state).await }
    };
    assert_eq!(me(fresh).await.status(), StatusCode::OK);
    for dead in [idle, old] {
        let response = me(dead).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        // The browser is told to forget a cookie that can never work again.
        assert_eq!(set_cookie(&response).as_deref(), Some(CLEARED));
    }

    // A garbled cookie is treated like a dead one.
    let response = me("not-a-token".to_owned()).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(set_cookie(&response).as_deref(), Some(CLEARED));
}

#[sqlx::test(migrations = false)]
async fn the_sessions_list_shows_ones_own_active_sessions(pool: PgPool) {
    let world = World::new(pool).await;
    let response = Call::get("/api/sessions")
        .session(&world.alice.token)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json(response).await;
    let sessions = body["sessions"].as_array().unwrap();
    let mut ids: Vec<(String, bool)> = sessions
        .iter()
        .map(|s| {
            (
                s["id"].as_str().unwrap().to_owned(),
                s["current"].as_bool().unwrap(),
            )
        })
        .collect();
    ids.sort();
    let mut expected = vec![
        (world.alice.session.to_string(), true),
        (world.alice.spare_session.to_string(), false),
    ];
    expected.sort();
    assert_eq!(ids, expected, "Alice's two sessions, and nobody else's");
}

#[sqlx::test(migrations = false)]
async fn a_revoked_session_stops_working_at_once(pool: PgPool) {
    let world = World::new(pool).await;
    let (alice, bob) = (&world.alice, &world.bob);
    let (other_device, other_id) =
        session(world.admin(), alice.id, "active", "1 hour", "1 hour").await;

    // Someone else's session id: not found, and it keeps working.
    let response = Call::delete(format!("/api/sessions/{}", bob.session))
        .session(&alice.token)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let response = Call::get("/api/me")
        .session(&bob.token)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::OK);

    // Her own other device: gone, at once.
    let response = Call::delete(format!("/api/sessions/{other_id}"))
        .session(&alice.token)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(set_cookie(&response), None, "the current cookie stays");
    let response = Call::get("/api/me")
        .session(&other_device)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // Her current session: gone, and its cookie deleted.
    let response = Call::delete(format!("/api/sessions/{}", alice.session))
        .session(&alice.token)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(set_cookie(&response).as_deref(), Some(CLEARED));
    let response = Call::get("/api/me")
        .session(&alice.token)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // A malformed id is simply not found.
    let response = Call::delete("/api/sessions/not-a-uuid")
        .session(&bob.token)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn revoke_all_ends_every_other_session_of_the_caller(pool: PgPool) {
    let world = World::new(pool).await;
    let admin = world.admin();
    let alice = &world.alice;
    let (phone, _) = session(admin, alice.id, "active", "2 days", "1 day").await;
    let (_, pending) = session(admin, alice.id, "second_factor", "1 minute", "1 minute").await;

    let response = Call::post("/api/sessions/revoke-all")
        .session(&alice.token)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    // The spare session, the phone and the pending one.
    assert_eq!(json(response).await, serde_json::json!({ "revoked": 3 }));

    for (token, expected) in [
        (alice.token.as_str(), StatusCode::OK),
        (phone.as_str(), StatusCode::UNAUTHORIZED),
        (world.bob.token.as_str(), StatusCode::OK),
    ] {
        let response = Call::get("/api/me").session(token).send(&world.state).await;
        assert_eq!(response.status(), expected);
    }
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE id = $1")
        .bind(pending)
        .fetch_one(admin)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrations = false)]
async fn logout_deletes_the_session_and_the_cookie(pool: PgPool) {
    let world = World::new(pool).await;
    let alice = &world.alice;

    let response = Call::post("/api/auth/logout")
        .session(&alice.token)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(set_cookie(&response).as_deref(), Some(CLEARED));
    let response = Call::get("/api/me")
        .session(&alice.token)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE id = $1")
        .bind(alice.session)
        .fetch_one(world.admin())
        .await
        .unwrap();
    assert_eq!(
        remaining, 0,
        "deleted on the server, not just in the browser"
    );

    // Idempotent: no session, still 204 and a cleared cookie.
    for token in [None, Some(alice.token.as_str())] {
        let mut call = Call::post("/api/auth/logout");
        call.cookie = token;
        let response = call.send(&world.state).await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(set_cookie(&response).as_deref(), Some(CLEARED));
    }

    // A pending session can be abandoned the same way.
    let (pending, pending_id) = session(
        world.admin(),
        world.bob.id,
        "second_factor",
        "1 minute",
        "1 minute",
    )
    .await;
    let response = Call::post("/api/auth/logout")
        .session(&pending)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE id = $1")
        .bind(pending_id)
        .fetch_one(world.admin())
        .await
        .unwrap();
    assert_eq!(remaining, 0);
}

#[sqlx::test(migrations = false)]
async fn state_changing_requests_need_the_apps_own_origin(pool: PgPool) {
    let world = World::new(pool).await;
    let token = world.alice.token.clone();

    for origin in [
        None,
        Some("https://evil.example.test"),
        Some("http://app.example.test"),
        Some("https://app.example.test.evil.test"),
        Some("null"),
    ] {
        for call in [
            Call::post("/api/auth/logout"),
            Call::post("/api/sessions/revoke-all"),
            Call::delete(format!("/api/sessions/{}", world.alice.spare_session)),
            Call::post("/api/nowhere"),
        ] {
            let uri = call.uri.clone();
            let response = call.session(&token).origin(origin).send(&world.state).await;
            assert_eq!(
                response.status(),
                StatusCode::FORBIDDEN,
                "{uri} with {origin:?}"
            );
            assert_eq!(
                json(response).await,
                serde_json::json!({ "error": "bad_origin" })
            );
        }
    }
    // Nothing happened: both sessions still work.
    let response = Call::get("/api/sessions")
        .session(&token)
        .send(&world.state)
        .await;
    assert_eq!(
        json(response).await["sessions"].as_array().unwrap().len(),
        2
    );

    // Reads need no Origin; the right one is accepted.
    let response = Call::get("/api/me")
        .session(&token)
        .origin(None)
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let response = Call::post("/api/sessions/revoke-all")
        .session(&token)
        .origin(Some("https://APP.example.test"))
        .send(&world.state)
        .await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn sensitive_actions_need_a_re_authentication_within_ten_minutes(pool: PgPool) {
    let world = World::new(pool).await;
    let admin = world.admin();
    let alice = world.alice.id;
    // authenticated_at = created_at in these fixtures.
    let (stale, _) = session(admin, alice, "active", "11 minutes", "1 minute").await;
    let (fresh, _) = session(admin, alice, "active", "9 minutes", "1 minute").await;
    let (enrolling, _) = session(admin, alice, "enrollment", "1 minute", "1 minute").await;
    let (second_factor, _) = session(admin, alice, "second_factor", "1 minute", "1 minute").await;

    // RecentAuth: regenerating recovery codes.
    let codes = |token: Option<String>| {
        let state = world.state.clone();
        async move {
            let mut call = Call::post("/api/auth/recovery-codes");
            call.cookie = token.as_deref();
            let response = call.send(&state).await;
            (response.status(), json(response).await)
        }
    };
    assert_eq!(
        codes(Some(stale.clone())).await,
        (
            StatusCode::FORBIDDEN,
            serde_json::json!({ "error": "reauthentication_required" })
        )
    );
    // Past the check: the handler itself is not built yet.
    assert_eq!(
        codes(Some(fresh.clone())).await,
        (
            StatusCode::NOT_IMPLEMENTED,
            serde_json::json!({ "error": "not_implemented" })
        )
    );
    for token in [None, Some(enrolling.clone()), Some(second_factor.clone())] {
        assert_eq!(codes(token).await.0, StatusCode::UNAUTHORIZED);
    }

    // EnrollmentOrRecentAuth: adding an authenticator app.
    for (token, expected) in [
        (stale, StatusCode::FORBIDDEN),
        (fresh, StatusCode::NOT_IMPLEMENTED),
        (enrolling, StatusCode::NOT_IMPLEMENTED),
        (second_factor, StatusCode::UNAUTHORIZED),
    ] {
        let response = Call::post("/api/auth/totp/enroll")
            .session(&token)
            .send(&world.state)
            .await;
        assert_eq!(response.status(), expected);
    }
}

#[sqlx::test(migrations = false)]
async fn sign_in_steps_accept_only_their_own_stage(pool: PgPool) {
    let world = World::new(pool).await;
    let admin = world.admin();
    let bob = world.bob.id;
    let (second_factor, _) = session(admin, bob, "second_factor", "1 minute", "1 minute").await;
    let (enrolling, _) = session(admin, bob, "enrollment", "1 minute", "1 minute").await;
    let active = world.bob.token.clone();
    let body = serde_json::json!({ "code": "123456" });

    for (path, token, expected) in [
        (
            "/api/auth/recovery/verify",
            &second_factor,
            StatusCode::NOT_IMPLEMENTED,
        ),
        (
            "/api/auth/recovery/verify",
            &active,
            StatusCode::UNAUTHORIZED,
        ),
        (
            "/api/auth/recovery/verify",
            &enrolling,
            StatusCode::UNAUTHORIZED,
        ),
        (
            "/api/auth/totp/verify",
            &second_factor,
            StatusCode::NOT_IMPLEMENTED,
        ),
        (
            "/api/auth/totp/verify",
            &active,
            StatusCode::NOT_IMPLEMENTED,
        ),
        (
            "/api/auth/totp/verify",
            &enrolling,
            StatusCode::UNAUTHORIZED,
        ),
    ] {
        let response = Call::post(path)
            .session(token)
            .json(body.clone())
            .send(&world.state)
            .await;
        assert_eq!(response.status(), expected, "{path}");
    }
}

#[sqlx::test(migrations = false)]
async fn malformed_bodies_are_json_errors(pool: PgPool) {
    let world = World::new(pool).await;
    let token = world.alice.token.clone();
    for (body, content_type, expected) in [
        (
            "{\"code\":",
            "application/json",
            ("invalid_request", StatusCode::BAD_REQUEST),
        ),
        (
            "{\"code\":\"1\",\"extra\":1}",
            "application/json",
            ("invalid_request", StatusCode::BAD_REQUEST),
        ),
        (
            "{\"code\":\"123456\"}",
            "text/plain",
            ("unsupported_media_type", StatusCode::UNSUPPORTED_MEDIA_TYPE),
        ),
    ] {
        let request = http::Request::post("/api/auth/totp/verify")
            .header("origin", common::ORIGIN)
            .header("cookie", format!("__Host-pfl_session={token}"))
            .header("content-type", content_type)
            .body(axum::body::Body::from(body))
            .unwrap();
        let response = tower::ServiceExt::oneshot(pfl_api::router(world.state.clone()), request)
            .await
            .unwrap();
        assert_eq!(response.status(), expected.1, "{body}");
        assert_eq!(
            json(response).await,
            serde_json::json!({ "error": expected.0 })
        );
    }
}
