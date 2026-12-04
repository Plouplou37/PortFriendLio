//! The OpenAPI document: the contract the web app's typed client is generated from
//! (ADR-0004). Served at `GET /api/openapi.json` and printed by `api openapi`.

use axum::Json;
use pfl_platform::http::{ErrorBody, Health};
use utoipa::OpenApi;

use crate::health::{self, Readiness};

/// The API description. Add each new route to `paths` and its types to `schemas`.
#[derive(Debug, OpenApi)]
#[openapi(
    info(
        title = "PortFriendLio API",
        description = "Share portfolios as weights, never amounts. Every route lives under /api. \
                       Decimals travel as strings (ADR-0008).",
    ),
    paths(health::live, health::ready),
    components(schemas(Health, Readiness, ErrorBody)),
    tags((name = "health", description = "Liveness and readiness probes")),
)]
pub struct ApiDoc;

/// The document as pretty-printed JSON, as written by `api openapi`.
pub fn to_pretty_json() -> Result<String, serde_json::Error> {
    ApiDoc::openapi().to_pretty_json()
}

pub(crate) async fn serve() -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}
