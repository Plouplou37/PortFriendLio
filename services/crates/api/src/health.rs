//! Liveness and readiness probes.

use std::time::Duration;

use axum::Json;
use axum::extract::State;
use http::StatusCode;
use pfl_platform::http::Health;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::{AppState, SERVICE, VERSION};

/// Upper bound on the readiness round trip, so a hung database fails the probe quickly.
const READINESS_TIMEOUT: Duration = Duration::from_secs(2);

pub(crate) fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(live))
        .routes(routes!(ready))
}

/// Whether the database schema matches the migrations compiled into this binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SchemaState {
    /// Same version: the `migrate` job ran for this build.
    Current,
    /// Older: migrations of this build were not applied (run the `migrate` job).
    Behind,
    /// Newer: the database was migrated by a more recent build.
    Ahead,
    /// The database could not be asked.
    Unknown,
}

/// Readiness payload.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Readiness {
    /// `ready` when the api can serve traffic, `unavailable` otherwise.
    #[schema(example = "ready")]
    pub status: &'static str,
    /// `ok` or `unreachable`.
    #[schema(example = "ok")]
    pub database: &'static str,
    /// Whether the schema matches this build. Ready only when `current`.
    #[schema(required = false)]
    pub schema: SchemaState,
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

/// The api can serve traffic: Postgres answers and its schema is the one this build
/// expects.
#[utoipa::path(
    get,
    path = "/api/health/ready",
    tag = "health",
    responses(
        (status = OK, description = "Postgres is reachable and the schema is current", body = Readiness),
        (status = SERVICE_UNAVAILABLE, description = "Postgres is unreachable, or the schema doesn't match this build", body = Readiness),
    ),
)]
pub(crate) async fn ready(State(state): State<AppState>) -> (StatusCode, Json<Readiness>) {
    let answer = tokio::time::timeout(READINESS_TIMEOUT, pfl_db::schema_version(&state.db)).await;
    let schema = match answer {
        Ok(Ok(version)) => schema_state(version, pfl_db::latest_migration()),
        Ok(Err(error)) => {
            tracing::warn!(%error, "readiness: database unreachable");
            return unavailable("unreachable", SchemaState::Unknown);
        }
        Err(_) => {
            tracing::warn!("readiness: database did not answer in time");
            return unavailable("unreachable", SchemaState::Unknown);
        }
    };
    if schema == SchemaState::Current {
        (
            StatusCode::OK,
            Json(Readiness {
                status: "ready",
                database: "ok",
                schema,
            }),
        )
    } else {
        tracing::warn!(
            ?schema,
            "readiness: the database schema does not match this build"
        );
        unavailable("ok", schema)
    }
}

fn unavailable(database: &'static str, schema: SchemaState) -> (StatusCode, Json<Readiness>) {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(Readiness {
            status: "unavailable",
            database,
            schema,
        }),
    )
}

fn schema_state(applied: Option<i64>, expected: i64) -> SchemaState {
    match applied {
        Some(version) if version == expected => SchemaState::Current,
        Some(version) if version > expected => SchemaState::Ahead,
        _ => SchemaState::Behind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_schema_is_compared_with_the_build() {
        assert_eq!(schema_state(Some(5), 5), SchemaState::Current);
        assert_eq!(schema_state(Some(4), 5), SchemaState::Behind);
        assert_eq!(schema_state(None, 5), SchemaState::Behind);
        assert_eq!(schema_state(Some(6), 5), SchemaState::Ahead);
    }
}
