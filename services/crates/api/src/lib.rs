//! The PortFriendLio HTTP API.
//!
//! Every route lives under `/api`: Caddy forwards `/api/*` here with the path unchanged
//! and everything else to the web app. Wave 1 serves the probes and the OpenAPI document;
//! business modules (circles, portfolios, trades, following, chat) plug into [`router`].

pub mod config;
mod health;
pub mod openapi;

use std::future::Future;
use std::time::Duration;

use anyhow::Context as _;
use axum::Router;
use axum::routing::get;
use http::HeaderValue;
use http::header::{CACHE_CONTROL, X_CONTENT_TYPE_OPTIONS};
use pfl_db::PoolSettings;
use pfl_platform::http::{HttpLimits, method_not_allowed, not_found, with_common_layers};
use sqlx::PgPool;
use tower_http::set_header::SetResponseHeaderLayer;

pub use config::ApiConfig;

/// Name reported by the health endpoint and in telemetry.
pub const SERVICE: &str = "api";

/// Version reported by the health endpoint and the OpenAPI document.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Limits for every api request. JSON bodies are small; uploads go to the importer.
pub const LIMITS: HttpLimits = HttpLimits {
    request_timeout: Duration::from_secs(15),
    body_limit_bytes: 1024 * 1024,
};

/// Shared state handed to every handler.
#[derive(Debug, Clone)]
pub struct AppState {
    /// Connection pool.
    pub db: PgPool,
}

/// Builds the full HTTP application.
pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health::live))
        .route("/health/ready", get(health::ready))
        .route("/openapi.json", get(openapi::serve))
        .method_not_allowed_fallback(method_not_allowed);

    let app = Router::new()
        .nest("/api", api)
        .fallback(not_found)
        .with_state(state)
        // Responses may carry a user's own amounts: never let a browser or proxy cache them.
        .layer(SetResponseHeaderLayer::overriding(
            CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ));
    with_common_layers(app, LIMITS)
}

/// Connects to Postgres, applies pending migrations, then serves until `shutdown` resolves.
pub async fn serve(
    config: ApiConfig,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let settings = PoolSettings::new("pfl-api");
    let db = pfl_db::connect(&config.database_url, &settings, Duration::from_secs(30))
        .await
        .context("connecting to Postgres")?;

    pfl_db::MIGRATOR
        .run(&db)
        .await
        .context("applying database migrations")?;
    tracing::info!(
        latest = pfl_db::MIGRATOR
            .iter()
            .map(|m| m.version)
            .max()
            .unwrap_or_default(),
        "database schema is up to date"
    );

    let listener = tokio::net::TcpListener::bind(config.bind_addr)
        .await
        .with_context(|| format!("binding {}", config.bind_addr))?;
    tracing::info!(address = %config.bind_addr, "listening");

    axum::serve(listener, router(AppState { db: db.clone() }))
        .with_graceful_shutdown(shutdown)
        .await
        .context("serving HTTP")?;
    db.close().await;
    Ok(())
}
