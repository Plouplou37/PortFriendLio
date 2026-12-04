//! HTTP plumbing shared by every service: the middleware stack, JSON errors and the
//! liveness payload.

use std::any::Any;
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::{DefaultBodyLimit, MatchedPath};
use axum::response::{IntoResponse, Response};
use http::header::{AUTHORIZATION, COOKIE, PROXY_AUTHORIZATION, SET_COOKIE};
use http::{Request, StatusCode};
use serde::Serialize;
use tower::ServiceBuilder;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::sensitive_headers::{
    SetSensitiveRequestHeadersLayer, SetSensitiveResponseHeadersLayer,
};
use tower_http::timeout::{RequestBodyDeadlineLayer, TimeoutLayer};
use tower_http::trace::{DefaultOnResponse, TraceLayer};
use tracing::{Level, Span};

/// Liveness payload: `{"status":"ok","service":"api","version":"0.1.0"}`.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Health {
    /// Always `ok`: answering at all is the signal.
    #[cfg_attr(feature = "openapi", schema(example = "ok"))]
    pub status: &'static str,
    /// Service name.
    #[cfg_attr(feature = "openapi", schema(example = "api"))]
    pub service: &'static str,
    /// Semantic version of the running build.
    #[cfg_attr(feature = "openapi", schema(example = "0.1.0"))]
    pub version: &'static str,
}

impl Health {
    /// The payload for a live service.
    pub const fn ok(service: &'static str, version: &'static str) -> Self {
        Self {
            status: "ok",
            service,
            version,
        }
    }
}

/// Body of every error response: a stable, machine-readable code and nothing else, so
/// errors never echo input or internals.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ErrorBody {
    /// Snake-case error code, e.g. `not_found`.
    #[cfg_attr(feature = "openapi", schema(example = "not_found"))]
    pub error: &'static str,
}

/// Builds a JSON error response.
pub fn error_response(status: StatusCode, code: &'static str) -> Response {
    (status, Json(ErrorBody { error: code })).into_response()
}

/// Fallback handler for unknown routes.
#[allow(clippy::unused_async, reason = "axum handlers are async functions")]
pub async fn not_found() -> Response {
    error_response(StatusCode::NOT_FOUND, "not_found")
}

/// Fallback handler for a known route called with the wrong method.
#[allow(clippy::unused_async, reason = "axum handlers are async functions")]
pub async fn method_not_allowed() -> Response {
    error_response(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed")
}

/// Per-service HTTP limits.
#[derive(Debug, Clone, Copy)]
pub struct HttpLimits {
    /// Whole-request deadline; past it the client gets `503`.
    pub request_timeout: Duration,
    /// Largest accepted request body; past it the client gets `413`.
    pub body_limit_bytes: usize,
}

/// Wraps `router` in the middleware every service needs, outermost first:
///
/// 1. credentials headers are marked sensitive, so no layer ever logs them;
/// 2. a request id (`x-request-id`) is set unless the caller sent one;
/// 3. one span per request, recording the route template (never the raw path or query
///    string, which could hold ids or tokens) and the request id;
/// 4. the request id is copied onto the response;
/// 5. a panic becomes a JSON `500` instead of a dropped connection;
/// 6. a deadline for the whole request and another for receiving the body (slow-client
///    protection);
/// 7. a body-size limit, enforced up front from `Content-Length` and while streaming.
pub fn with_common_layers<S>(router: Router<S>, limits: HttpLimits) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.layer(
        ServiceBuilder::new()
            .layer(SetSensitiveRequestHeadersLayer::new([
                AUTHORIZATION,
                PROXY_AUTHORIZATION,
                COOKIE,
            ]))
            .layer(SetSensitiveResponseHeadersLayer::new([SET_COOKIE]))
            .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
            .layer(
                TraceLayer::new_for_http()
                    .make_span_with(request_span)
                    .on_response(DefaultOnResponse::new().level(Level::INFO)),
            )
            .layer(PropagateRequestIdLayer::x_request_id())
            .layer(CatchPanicLayer::custom(panic_response))
            .layer(TimeoutLayer::with_status_code(
                StatusCode::SERVICE_UNAVAILABLE,
                limits.request_timeout,
            ))
            .layer(RequestBodyDeadlineLayer::new(limits.request_timeout))
            .layer(RequestBodyLimitLayer::new(limits.body_limit_bytes))
            .layer(DefaultBodyLimit::max(limits.body_limit_bytes)),
    )
}

fn request_span<B>(request: &Request<B>) -> Span {
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched", MatchedPath::as_str);
    let request_id = request
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    tracing::info_span!(
        "http_request",
        method = %request.method(),
        route,
        request_id,
        otel.kind = "server",
    )
}

fn panic_response(_panic: Box<dyn Any + Send + 'static>) -> Response {
    // The panic payload may contain data from the request: log that it happened, not what it said.
    tracing::error!("request handler panicked");
    error_response(StatusCode::INTERNAL_SERVER_ERROR, "internal")
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::routing::{get, post};
    use http_body_util::BodyExt as _;
    use tower::ServiceExt as _;

    use super::*;

    fn app() -> Router {
        let router = Router::new()
            .route("/ok", get(|| async { "fine" }))
            .route(
                "/echo",
                post(|body: String| async move { body.len().to_string() }),
            )
            .route(
                "/slow",
                get(|| async {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    "late"
                }),
            )
            .route("/panic", get(panicking_handler))
            .method_not_allowed_fallback(method_not_allowed)
            .fallback(not_found);
        with_common_layers(
            router,
            HttpLimits {
                request_timeout: Duration::from_millis(200),
                body_limit_bytes: 16,
            },
        )
    }

    async fn panicking_handler() -> &'static str {
        panic!("handler bug")
    }

    async fn body_json(response: Response) -> serde_json::Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn every_response_carries_a_request_id() {
        let response = app()
            .oneshot(Request::get("/ok").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(response.headers().contains_key("x-request-id"));
    }

    #[tokio::test]
    async fn caller_request_id_is_propagated() {
        let response = app()
            .oneshot(
                Request::get("/ok")
                    .header("x-request-id", "req-123")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.headers()["x-request-id"], "req-123");
    }

    #[tokio::test]
    async fn unknown_route_is_a_json_404() {
        let response = app()
            .oneshot(Request::get("/nope").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(body_json(response).await["error"], "not_found");
    }

    #[tokio::test]
    async fn wrong_method_is_a_json_405() {
        let response = app()
            .oneshot(Request::post("/ok").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(body_json(response).await["error"], "method_not_allowed");
    }

    #[tokio::test]
    async fn oversized_body_is_rejected() {
        let response = app()
            .oneshot(
                Request::post("/echo")
                    .body(Body::from("x".repeat(17)))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn slow_handler_times_out() {
        let response = app()
            .oneshot(Request::get("/slow").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn panic_becomes_a_json_500() {
        let response = app()
            .oneshot(Request::get("/panic").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body_json(response).await["error"], "internal");
    }
}
