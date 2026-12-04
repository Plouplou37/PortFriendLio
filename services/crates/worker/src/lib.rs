//! The PortFriendLio worker: runs the jobs that the api writes to the transactional
//! outbox ([ADR-0011]), with retries, backoff and dead letters.
//!
//! It also serves `GET /health` on port 8081 for the container health check. It never
//! applies migrations: the one-shot `migrate` job does, and Compose starts the worker
//! only once it has succeeded. It connects as `pfl_worker`, under row-level security
//! (ADR-0025).
//!
//! [ADR-0011]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0011-transactional-outbox-postgres-queue.md

pub mod config;
pub mod email;
pub mod outbox;

use std::future::Future;
use std::time::Duration;

use anyhow::Context as _;
use axum::Json;
use axum::Router;
use axum::routing::get;
use pfl_db::PoolSettings;
use pfl_platform::http::{Health, HttpLimits, method_not_allowed, not_found, with_common_layers};
use tokio_util::sync::CancellationToken;

pub use config::WorkerConfig;
use outbox::{Consumer, HandlerRegistry, OutboxSettings};

/// Name reported by the health endpoint and in telemetry.
pub const SERVICE: &str = "worker";

/// Version reported by the health endpoint.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The worker only serves its health probe: tiny bodies, short deadline.
pub const LIMITS: HttpLimits = HttpLimits {
    request_timeout: Duration::from_secs(5),
    body_limit_bytes: 1024,
};

/// Upper bound on closing the pool at shutdown, so a stuck connection cannot outlast
/// Compose's grace period.
const POOL_CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

/// The worker's HTTP surface: `GET /health` (liveness, no dependency checks).
pub fn router() -> Router {
    let app = Router::new()
        .route("/health", get(health))
        .method_not_allowed_fallback(method_not_allowed)
        .fallback(not_found);
    with_common_layers(app, LIMITS)
}

async fn health() -> Json<Health> {
    Json(Health::ok(SERVICE, VERSION))
}

/// The job handlers, one per topic. None yet: `email.send` is registered once its
/// sender exists ([`email::register`]), and business handlers (notify followers, open
/// circle threads) arrive with the features that enqueue them.
pub fn handlers() -> HandlerRegistry {
    HandlerRegistry::new()
}

/// Connects to Postgres, then runs the outbox consumer and the health endpoint until
/// `shutdown` resolves.
///
/// If either of them stops on its own (a panic, a lost listener), the other is stopped
/// too and an error is returned, so the container exits and its restart policy takes
/// over instead of reporting healthy while doing nothing.
pub async fn serve(
    config: WorkerConfig,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let settings = PoolSettings {
        // One connection per job of a batch, plus the poll itself.
        max_connections: u32::from(OutboxSettings::default().batch_size) + 2,
        ..PoolSettings::new("pfl-worker")
    };
    let db = pfl_db::connect(&config.database_url, &settings, Duration::from_secs(30))
        .await
        .context("connecting to Postgres")?;
    let consumer = Consumer::new(db.clone(), handlers(), OutboxSettings::default())
        .context("invalid outbox settings")?;

    let listener = tokio::net::TcpListener::bind(config.bind_addr)
        .await
        .with_context(|| format!("binding {}", config.bind_addr))?;
    tracing::info!(address = %config.bind_addr, "listening");

    // Cancelled by the shutdown signal, or by whichever task ends first.
    let stop = CancellationToken::new();
    let consumer_task = tokio::spawn({
        let stop = stop.clone();
        async move {
            let _stop_on_exit = stop.clone().drop_guard();
            consumer.run(stop).await;
        }
    });
    let http_task = tokio::spawn({
        let stop = stop.clone();
        async move {
            let _stop_on_exit = stop.clone().drop_guard();
            axum::serve(listener, router())
                .with_graceful_shutdown(stop.cancelled_owned())
                .await
        }
    });

    let requested = tokio::select! {
        () = shutdown => true,
        () = stop.cancelled() => false,
    };
    stop.cancel();
    let (consumer_result, http_result) = tokio::join!(consumer_task, http_task);
    if tokio::time::timeout(POOL_CLOSE_TIMEOUT, db.close())
        .await
        .is_err()
    {
        tracing::warn!("database connections were still busy at shutdown");
    }

    consumer_result.context("the outbox consumer panicked")?;
    http_result
        .context("the HTTP server panicked")?
        .context("serving HTTP")?;
    anyhow::ensure!(requested, "a worker task stopped unexpectedly");
    Ok(())
}
