//! The api's HTTP surface, driven in-process with `tower::ServiceExt::oneshot` (no
//! network). Tests marked `#[sqlx::test]` need `DATABASE_URL` pointing at a throwaway
//! Postgres (`just test-db`, see `services/README.md`).

// Test helpers outside `#[test]` functions are still test code.
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use axum::body::Body;
use axum::response::Response;
use http::{Request, StatusCode};
use http_body_util::BodyExt as _;
use pfl_api::router;
use pfl_db::testing::TestDb;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt as _;

mod common;

use common::state;

/// A pool that points at a closed port: anything that touches it fails fast.
fn unreachable_db() -> PgPool {
    PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy("postgres://nobody@127.0.0.1:1/none")
        .unwrap()
}

async fn get(db: PgPool, uri: &str) -> Response {
    router(state(db))
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn json(response: Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn health_reports_service_and_version() {
    let response = get(unreachable_db(), "/api/health").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json(response).await,
        serde_json::json!({ "status": "ok", "service": "api", "version": env!("CARGO_PKG_VERSION") })
    );
}

#[tokio::test]
async fn health_does_not_depend_on_the_database() {
    let response = get(unreachable_db(), "/api/health").await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn ready_is_503_when_the_database_is_unreachable() {
    let response = get(unreachable_db(), "/api/health/ready").await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(json(response).await["database"], "unreachable");
}

#[sqlx::test(migrations = false)]
async fn ready_is_200_when_the_database_answers_with_the_current_schema(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let response = get(db.api.clone(), "/api/health/ready").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json(response).await,
        serde_json::json!({ "status": "ready", "database": "ok", "schema": "current" })
    );
}

#[sqlx::test(migrations = false)]
async fn ready_is_503_when_the_schema_is_behind_this_build(pool: PgPool) {
    let db = TestDb::new(pool).await;
    // As if the latest migration had not run yet.
    sqlx::query(
        "DELETE FROM _sqlx_migrations WHERE version = (SELECT max(version) FROM _sqlx_migrations)",
    )
    .execute(&db.admin)
    .await
    .unwrap();
    let response = get(db.api.clone(), "/api/health/ready").await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        json(response).await,
        serde_json::json!({ "status": "unavailable", "database": "ok", "schema": "behind" })
    );
}

#[sqlx::test(migrations = false)]
async fn migrations_apply_on_an_empty_database_and_are_idempotent(pool: PgPool) {
    // TestDb applies every migration once as pfl_migrator; a second run changes nothing.
    let db = TestDb::new(pool).await;
    let migrator = pfl_db::testing::connect_as(&db.admin, "pfl_migrator", 1).await;
    pfl_db::MIGRATOR.run(&migrator).await.unwrap();
    let applied: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE success")
        .fetch_one(&db.admin)
        .await
        .unwrap();
    assert_eq!(
        applied,
        i64::try_from(pfl_db::MIGRATOR.iter().count()).unwrap()
    );
}

#[tokio::test]
async fn openapi_document_is_served_and_lists_the_probes() {
    let response = get(unreachable_db(), "/api/openapi.json").await;
    assert_eq!(response.status(), StatusCode::OK);
    let document = json(response).await;
    assert!(document["openapi"].as_str().unwrap().starts_with("3."));
    assert_eq!(document["info"]["title"], "PortFriendLio API");
    assert_eq!(document["info"]["version"], env!("CARGO_PKG_VERSION"));
    for path in ["/api/health", "/api/health/ready", "/api/me"] {
        assert!(
            document["paths"][path]["get"].is_object(),
            "{path} is missing"
        );
    }
    assert_eq!(
        document["components"]["securitySchemes"]["session_cookie"],
        serde_json::json!({
            "type": "apiKey",
            "in": "cookie",
            "name": "__Host-pfl_session",
            "description": "The opaque session token set by the sign-in routes. HttpOnly: the web app never reads it."
        })
    );
}

#[tokio::test]
async fn openapi_subcommand_prints_the_served_document() {
    let printed: serde_json::Value =
        serde_json::from_str(&pfl_api::openapi::to_pretty_json().unwrap()).unwrap();
    let served = json(get(unreachable_db(), "/api/openapi.json").await).await;
    assert_eq!(printed, served);
}

#[tokio::test]
async fn unknown_routes_are_json_404s() {
    for uri in ["/api/nope", "/", "/healthz", "/api"] {
        let response = get(unreachable_db(), uri).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(
            json(response).await,
            serde_json::json!({ "error": "not_found" })
        );
    }
}

#[tokio::test]
async fn wrong_methods_are_json_405s() {
    let response = router(state(unreachable_db()))
        .oneshot(
            Request::delete("/api/health")
                .header("origin", common::ORIGIN)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        json(response).await,
        serde_json::json!({ "error": "method_not_allowed" })
    );
}

#[tokio::test]
async fn responses_are_never_cached_and_carry_a_request_id() {
    let response = get(unreachable_db(), "/api/health").await;
    let headers = response.headers();
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert!(headers.contains_key("x-request-id"));
}

#[tokio::test]
async fn oversized_bodies_are_rejected() {
    let body = vec![b'x'; pfl_api::LIMITS.body_limit_bytes + 1];
    let response = router(state(unreachable_db()))
        .oneshot(
            Request::post("/api/health")
                .header("content-length", body.len())
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
}
