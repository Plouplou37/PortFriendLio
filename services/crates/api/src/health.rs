//! Liveness and readiness probes.

use std::time::Duration;

use axum::Json;
use axum::extract::State;
use http::StatusCode;
use pfl_platform::http::Health;
use serde::Serialize;
use utoipa::ToSchema;

use crate::{AppState, SERVICE, VERSION};

/// Upper bound on the readiness round trip, so a hung database fails the probe quickly.
const READINESS_TIMEOUT: Duration = Duration::from_secs(2);

/// Readiness payload.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Readiness {
    /// `ready` when the api can serve traffic, `unavailable` otherwise.
    #[schema(example = "ready")]
    pub status: &'static str,
    /// `ok` or `unreachable`.
    #[schema(example = "ok")]
    pub database: &'static str,
}

/// The api process is up. Says nothing about its dependencies.
#[utoipa::path(
    get,
    path = "/api/health",
    tag = "health",
    responses((status = OK, description = "The api process is up", body = Health)),
)]
pub(crate) async fn live() -> Json<Health> {
    Json(Health::ok(SERVICE, VERSION))
}

/// The api can serve traffic: Postgres answers.
#[utoipa::path(
    get,
    path = "/api/health/ready",
    tag = "health",
    responses(
        (status = OK, description = "Postgres is reachable", body = Readiness),
        (status = SERVICE_UNAVAILABLE, description = "Postgres is unreachable", body = Readiness),
    ),
)]
pub(crate) async fn ready(State(state): State<AppState>) -> (StatusCode, Json<Readiness>) {
    match tokio::time::timeout(READINESS_TIMEOUT, pfl_db::ping(&state.db)).await {
        Ok(Ok(())) => (
            StatusCode::OK,
            Json(Readiness {
                status: "ready",
                database: "ok",
            }),
        ),
        outcome => {
            match outcome {
                Ok(Err(error)) => tracing::warn!(%error, "readiness: database unreachable"),
                _ => tracing::warn!("readiness: database did not answer in time"),
            }
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(Readiness {
                    status: "unavailable",
                    database: "unreachable",
                }),
            )
        }
    }
}
