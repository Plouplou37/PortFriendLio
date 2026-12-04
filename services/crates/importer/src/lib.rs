//! The PortFriendLio importer: reads untrusted broker files in a sandbox ([ADR-0012],
//! [ADR-0021]).
//!
//! It has no database access and no key (it does not even link the code for them; see
//! `tests/boundaries.rs`), sits alone with the api and the egress proxy on the `sandbox`
//! network, and can reach the internet only as `CONNECT api.anthropic.com:443` through
//! that proxy.
//!
//! * `GET /health`: liveness.
//! * `POST /internal/extract`: the api sends one file (`Content-Type` = its media type,
//!   body = its bytes) with `Authorization: Bearer <INTERNAL_TOKEN>`, and gets back the
//!   raw trade lines read from it, which the api then validates and turns into drafts.
//!
//! [ADR-0012]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0012-network-segmentation-single-entry.md
//! [ADR-0021]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0021-ai-file-reading-claude-opt-in.md

pub mod auth;
pub mod config;
pub mod reader;

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context as _;
use axum::body::Bytes;
use axum::extract::{FromRequest as _, Request, State};
use axum::response::{IntoResponse as _, Response};
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use http::StatusCode;
use http::header::CONTENT_TYPE;
use pfl_platform::http::{
    Health, HttpLimits, error_response, method_not_allowed, not_found, with_common_layers,
};

use auth::{BearerToken, require_bearer};
pub use config::ImporterConfig;
use reader::{AiReader, FileKind, ReadError, UploadedFile};

/// Name reported by the health endpoint and in telemetry.
pub const SERVICE: &str = "importer";

/// Version reported by the health endpoint.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Uploads up to 10 MiB (Caddy also caps `/api/*` bodies at 10 MB); reading a dense PDF
/// with a model can take a while.
pub const LIMITS: HttpLimits = HttpLimits {
    request_timeout: Duration::from_secs(90),
    body_limit_bytes: 10 * 1024 * 1024,
};

/// Shared state of the extract route.
#[derive(Clone)]
pub struct AppState {
    /// The AI reader, or `None` when AI file reading is disabled.
    pub reader: Option<Arc<dyn AiReader>>,
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("reader_enabled", &self.reader.is_some())
            .finish()
    }
}

/// Builds the HTTP application. Every `/internal/*` route requires the bearer token.
pub fn router(token: BearerToken, state: AppState) -> Router {
    let internal = Router::new()
        .route("/internal/extract", post(extract))
        .method_not_allowed_fallback(method_not_allowed)
        .with_state(state)
        .route_layer(middleware::from_fn_with_state(token, require_bearer));
    let app = Router::new()
        .route("/health", get(health))
        .method_not_allowed_fallback(method_not_allowed)
        .merge(internal)
        .fallback(not_found);
    with_common_layers(app, LIMITS)
}

async fn health() -> Json<Health> {
    Json(Health::ok(SERVICE, VERSION))
}

/// `POST /internal/extract`. Checks run cheapest first, and the body is only read once
/// the caller is authenticated (middleware), the reader is enabled and the declared type
/// is acceptable.
async fn extract(State(state): State<AppState>, request: Request) -> Response {
    let Some(reader) = state.reader else {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, "ai_reader_disabled");
    };
    let Some(declared) = request
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(FileKind::from_content_type)
    else {
        return unsupported_file_type();
    };
    let bytes = match Bytes::from_request(request, &()).await {
        Ok(bytes) => bytes,
        Err(rejection) if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            return error_response(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");
        }
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "unreadable_body"),
    };
    let Some(file) = UploadedFile::new(declared, bytes) else {
        return unsupported_file_type();
    };

    // Kind and size only: the content and the extracted lines are never logged.
    tracing::info!(kind = ?file.kind(), size = file.bytes().len(), "reading an uploaded file");
    match reader.extract(&file).await {
        Ok(output) => {
            tracing::info!(lines = output.lines.len(), "file read");
            Json(output).into_response()
        }
        Err(ReadError::Unreadable) => {
            tracing::info!("the file could not be read");
            error_response(StatusCode::UNPROCESSABLE_ENTITY, "unreadable_file")
        }
        Err(ReadError::Unavailable) => {
            tracing::warn!("the AI reader is unavailable");
            error_response(StatusCode::BAD_GATEWAY, "ai_reader_unavailable")
        }
    }
}

fn unsupported_file_type() -> Response {
    error_response(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_file_type")
}

/// The AI reader for this configuration. Wave 1 never has one: the Claude adapter
/// arrives in wave 2.
pub fn reader_from_config(config: &ImporterConfig) -> Option<Arc<dyn AiReader>> {
    if config.anthropic_api_key.is_some() {
        tracing::warn!(
            "ANTHROPIC_API_KEY is set but the Claude reader arrives in wave 2; AI file reading stays disabled"
        );
    } else {
        tracing::info!("AI file reading is disabled (no ANTHROPIC_API_KEY)");
    }
    None
}

/// Serves until `shutdown` resolves.
pub async fn serve(
    config: ImporterConfig,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let token = BearerToken::new(&config.internal_token);
    let state = AppState {
        reader: reader_from_config(&config),
    };
    let listener = tokio::net::TcpListener::bind(config.bind_addr)
        .await
        .with_context(|| format!("binding {}", config.bind_addr))?;
    tracing::info!(address = %config.bind_addr, "listening");

    axum::serve(listener, router(token, state))
        .with_graceful_shutdown(shutdown)
        .await
        .context("serving HTTP")
}
