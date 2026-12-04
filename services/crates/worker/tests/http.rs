//! The worker's HTTP surface, driven in-process with `tower::ServiceExt::oneshot`.

// Test helpers outside `#[test]` functions are still test code.
#![allow(clippy::unwrap_used)]

use axum::body::Body;
use axum::response::Response;
use http::{Request, StatusCode};
use http_body_util::BodyExt as _;
use tower::ServiceExt as _;

async fn get(uri: &str) -> Response {
    pfl_worker::router()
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
    let response = get("/health").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().contains_key("x-request-id"));
    assert_eq!(
        json(response).await,
        serde_json::json!({ "status": "ok", "service": "worker", "version": env!("CARGO_PKG_VERSION") })
    );
}

#[tokio::test]
async fn unknown_routes_are_json_404s() {
    for uri in ["/", "/api/health", "/health/ready"] {
        let response = get(uri).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(
            json(response).await,
            serde_json::json!({ "error": "not_found" })
        );
    }
}

#[test]
fn wave_one_registers_no_handlers() {
    assert!(pfl_worker::handlers().topics().is_empty());
}
