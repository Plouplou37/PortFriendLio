//! The importer's HTTP surface, driven in-process with `tower::ServiceExt::oneshot`.

// Test helpers outside `#[test]` functions are still test code.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::body::Body;
use axum::response::Response;
use http::{Request, StatusCode};
use http_body_util::BodyExt as _;
use pfl_domain::ExtractedLine;
use pfl_importer::auth::BearerToken;
use pfl_importer::reader::{AiReader, BoxFuture, ExtractionOutput, ReadError, UploadedFile};
use pfl_importer::{AppState, LIMITS, router};
use secrecy::SecretString;
use tower::ServiceExt as _;

const TOKEN: &str = "0123456789abcdef0123456789abcdef";
const PDF: &[u8] = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n1 0 obj\n";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

/// Answers with a fixed result and counts its calls.
struct FakeReader {
    result: Result<ExtractionOutput, ReadError>,
    calls: AtomicUsize,
}

impl AiReader for FakeReader {
    fn extract<'a>(
        &'a self,
        _file: &'a UploadedFile,
    ) -> BoxFuture<'a, Result<ExtractionOutput, ReadError>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let result = self.result.clone();
        Box::pin(async move { result })
    }
}

fn line() -> ExtractedLine {
    ExtractedLine {
        ticker: Some("CW8".to_owned()),
        isin: "LU1681043599".to_owned(),
        side: "buy".to_owned(),
        quantity: "3".to_owned(),
        price: "512.30".to_owned(),
        currency: "EUR".to_owned(),
        date: "2026-11-20".to_owned(),
    }
}

fn app(reader: Option<Arc<FakeReader>>) -> Router {
    let reader = reader.map(|reader| reader as Arc<dyn AiReader>);
    router(
        BearerToken::new(&SecretString::from(TOKEN)),
        AppState { reader },
    )
}

fn fake(result: Result<ExtractionOutput, ReadError>) -> Arc<FakeReader> {
    Arc::new(FakeReader {
        result,
        calls: AtomicUsize::new(0),
    })
}

fn upload(content_type: &str, body: &'static [u8]) -> http::request::Builder {
    Request::post("/internal/extract")
        .header("content-type", content_type)
        .header("content-length", body.len())
}

async fn send(app: Router, request: Request<Body>) -> Response {
    app.oneshot(request).await.unwrap()
}

async fn authorized(app: Router, content_type: &str, body: &'static [u8]) -> Response {
    let request = upload(content_type, body)
        .header("authorization", format!("Bearer {TOKEN}"))
        .body(Body::from(body))
        .unwrap();
    send(app, request).await
}

async fn json(response: Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn health_needs_no_token() {
    let response = send(
        app(None),
        Request::get("/health").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json(response).await,
        serde_json::json!({ "status": "ok", "service": "importer", "version": env!("CARGO_PKG_VERSION") })
    );
}

#[tokio::test]
async fn extract_rejects_missing_or_wrong_credentials() {
    let reader = fake(Ok(ExtractionOutput {
        lines: vec![line()],
    }));
    for authorization in [
        None,
        Some(format!("Basic {TOKEN}")),
        Some(format!("Bearer {TOKEN}x")),
        Some("Bearer 0123456789abcdef0123456789abcdeX".to_owned()),
        Some("Bearer ".to_owned()),
        Some(TOKEN.to_owned()),
    ] {
        let mut request = upload("application/pdf", PDF);
        if let Some(value) = &authorization {
            request = request.header("authorization", value);
        }
        let response = send(
            app(Some(reader.clone())),
            request.body(Body::from(PDF)).unwrap(),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{authorization:?}"
        );
        assert_eq!(response.headers()["www-authenticate"], "Bearer");
        assert_eq!(
            json(response).await,
            serde_json::json!({ "error": "unauthorized" })
        );
    }
    assert_eq!(reader.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn authentication_comes_before_everything_else() {
    // Reader disabled and unsupported type: an unauthenticated caller still learns nothing.
    let request = upload("text/csv", b"a,b")
        .body(Body::from(&b"a,b"[..]))
        .unwrap();
    assert_eq!(
        send(app(None), request).await.status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn extract_is_503_while_ai_reading_is_disabled() {
    let response = authorized(app(None), "application/pdf", PDF).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        json(response).await,
        serde_json::json!({ "error": "ai_reader_disabled" })
    );
}

#[tokio::test]
async fn extract_returns_the_raw_lines() {
    let reader = fake(Ok(ExtractionOutput {
        lines: vec![line()],
    }));
    let response = authorized(app(Some(reader.clone())), "application/pdf", PDF).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json(response).await,
        serde_json::json!({ "lines": [{
            "ticker": "CW8", "isin": "LU1681043599", "side": "buy", "quantity": "3",
            "price": "512.30", "currency": "EUR", "date": "2026-11-20"
        }] })
    );
    assert_eq!(reader.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn unsupported_or_mislabelled_files_are_415() {
    let reader = fake(Ok(ExtractionOutput { lines: vec![] }));
    for (content_type, body) in [
        ("text/csv", &b"ticker,isin\n"[..]),
        ("image/png", PDF),
        ("application/pdf", PNG),
        ("application/pdf", b"%PD"),
        ("application/octet-stream", PDF),
    ] {
        let response = authorized(app(Some(reader.clone())), content_type, body).await;
        assert_eq!(
            response.status(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "{content_type}"
        );
        assert_eq!(
            json(response).await,
            serde_json::json!({ "error": "unsupported_file_type" })
        );
    }
    assert_eq!(reader.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn reader_failures_map_to_stable_codes() {
    for (failure, status, code) in [
        (
            ReadError::Unreadable,
            StatusCode::UNPROCESSABLE_ENTITY,
            "unreadable_file",
        ),
        (
            ReadError::Unavailable,
            StatusCode::BAD_GATEWAY,
            "ai_reader_unavailable",
        ),
    ] {
        let response = authorized(app(Some(fake(Err(failure)))), "image/png", PNG).await;
        assert_eq!(response.status(), status);
        assert_eq!(json(response).await, serde_json::json!({ "error": code }));
    }
}

#[tokio::test]
async fn files_over_the_limit_are_413() {
    let mut body = PDF.to_vec();
    body.resize(LIMITS.body_limit_bytes + 1, b' ');
    let request = Request::post("/internal/extract")
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("content-type", "application/pdf")
        .header("content-length", body.len())
        .body(Body::from(body))
        .unwrap();
    let response = send(app(Some(fake(Err(ReadError::Unreadable)))), request).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn unknown_routes_and_methods_are_json_errors() {
    let response = send(
        app(None),
        Request::get("/internal/nope").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json(response).await,
        serde_json::json!({ "error": "not_found" })
    );

    let response = send(
        app(None),
        Request::post("/health").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        json(response).await,
        serde_json::json!({ "error": "method_not_allowed" })
    );
}
