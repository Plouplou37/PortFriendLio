//! The PortFriendLio HTTP API.
//!
//! Every route lives under `/api`: Caddy forwards `/api/*` here with the path unchanged
//! and everything else to the web app.
//!
//! * Who is asking: [`session`] (server-side sessions, the extractors every route
//!   declares its policy with) and [`origin`] (the CSRF `Origin` check).
//! * What they may do: [`policy`] (circle membership and roles, ADR-0020), and under it
//!   the database's row-level security ([`pfl_db::rls`], ADR-0025).
//! * The contract: [`routes`] and [`openapi`] (ADR-0027).
//!
//! The api connects as `pfl_api` and never changes the schema: the one-shot
//! [`migrate`] job does, as `pfl_migrator`, before the api starts.

pub mod accounts;
pub mod admin;
pub mod config;
pub mod enrollment;
pub mod error;
mod health;
pub mod openapi;
pub mod origin;
pub mod policy;
pub mod routes;
pub mod session;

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
use utoipa::OpenApi as _;
use utoipa_axum::router::OpenApiRouter;

pub use config::{AdminConfig, ApiConfig, MigrateConfig};
pub use origin::PublicOrigin;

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
    /// Connection pool, connected as `pfl_api`.
    pub db: PgPool,
    /// `PUBLIC_ORIGIN`: the only origin allowed to change anything, and the base of
    /// every link the api builds.
    pub origin: PublicOrigin,
}

/// Every documented route, with its OpenAPI description.
pub(crate) fn api_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(openapi::ApiDoc::openapi())
        .merge(health::router())
        .merge(routes::router())
}

/// Builds the full HTTP application.
pub fn router(state: AppState) -> Router {
    let (routes, _) = api_routes().split_for_parts();
    let app = routes
        .route("/api/openapi.json", get(openapi::serve))
        .method_not_allowed_fallback(method_not_allowed)
        .fallback(not_found)
        // Before routing: a cross-site request is refused whatever it targets.
        .layer(axum::middleware::from_fn_with_state(
            state.origin.clone(),
            origin::require_same_origin,
        ))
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

/// Connects to Postgres as `pfl_api`, then serves until `shutdown` resolves.
///
/// It never migrates. If the schema does not match this build, `/api/health/ready`
/// answers 503 (Compose only starts the api after a successful `migrate` job).
pub async fn serve(
    config: ApiConfig,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let settings = PoolSettings::new("pfl-api");
    let db = pfl_db::connect(&config.database_url, &settings, Duration::from_secs(30))
        .await
        .context("connecting to Postgres")?;
    match pfl_db::schema_version(&db).await {
        Ok(applied) if applied == Some(pfl_db::latest_migration()) => {
            tracing::info!(
                version = pfl_db::latest_migration(),
                "database schema is current"
            );
        }
        Ok(applied) => tracing::warn!(
            ?applied,
            expected = pfl_db::latest_migration(),
            "database schema does not match this build: run the migrate job"
        ),
        Err(error) => tracing::warn!(%error, "could not read the database schema version"),
    }

    let listener = tokio::net::TcpListener::bind(config.bind_addr)
        .await
        .with_context(|| format!("binding {}", config.bind_addr))?;
    tracing::info!(address = %config.bind_addr, "listening");

    let state = AppState {
        db: db.clone(),
        origin: config.public_origin,
    };
    axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown)
        .await
        .context("serving HTTP")?;
    db.close().await;
    Ok(())
}

/// The one-shot `migrate` job: connects as `pfl_migrator`, applies pending migrations
/// (under a Postgres advisory lock, so concurrent runs are safe) and returns.
pub async fn migrate(config: MigrateConfig) -> anyhow::Result<()> {
    let settings = PoolSettings {
        max_connections: 2,
        // A migration may legitimately take longer than a request.
        statement_timeout: Duration::from_mins(10),
        ..PoolSettings::new("pfl-migrate")
    };
    let db = pfl_db::connect(&config.database_url, &settings, Duration::from_secs(60))
        .await
        .context("connecting to Postgres")?;
    let before = pfl_db::schema_version(&db).await.ok().flatten();
    pfl_db::MIGRATOR
        .run(&db)
        .await
        .context("applying database migrations")?;
    tracing::info!(
        before = ?before,
        now = pfl_db::latest_migration(),
        "database schema is up to date"
    );
    db.close().await;
    Ok(())
}
