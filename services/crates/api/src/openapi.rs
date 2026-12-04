//! The OpenAPI document: the contract the web app's typed client is generated from
//! (ADR-0004, ADR-0027). Served at `GET /api/openapi.json` and printed by `api openapi`.
//!
//! Routes are registered with `utoipa_axum::routes!`, which adds each handler to the
//! router and its `#[utoipa::path]` to this document in one step: a served route can't be
//! missing from the contract.

use std::sync::OnceLock;

use axum::Json;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
use utoipa::{Modify, OpenApi};

use crate::error::{ErrorBody, ErrorCode};
use crate::session::SESSION_COOKIE;

/// The parts of the document that are not routes: metadata, tags, security scheme and
/// shared schemas.
#[derive(Debug, OpenApi)]
#[openapi(
    info(
        title = "PortFriendLio API",
        description = "Share portfolios as weights, never amounts. Every route lives under /api. \
                       Decimals travel as strings (ADR-0008).\n\n\
                       **Errors** are `{\"error\": \"<code>\"}` with a stable code (`ErrorCode`).\n\n\
                       **Sessions** live in the `__Host-pfl_session` cookie (HttpOnly, Secure, \
                       SameSite=Strict). Routes with the `session_cookie` requirement answer \
                       `401 unauthenticated` without a valid session.\n\n\
                       **CSRF**: every request other than GET or HEAD must carry an `Origin` header \
                       equal to the app's origin, or it is refused with `403 bad_origin`.\n\n\
                       **Not found vs forbidden**: a circle the caller doesn't belong to answers \
                       `404 not_found`, never `403`, so ids reveal nothing.",
    ),
    components(schemas(ErrorBody, ErrorCode)),
    modifiers(&SessionCookie),
    tags(
        (name = "health", description = "Liveness and readiness probes"),
        (name = "auth", description = "Sign-in, enrollment and second factors (passwordless, two factors)"),
        (name = "account", description = "The signed-in user and their sessions"),
        (name = "invites", description = "Invite links, before sign-in"),
        (name = "circles", description = "Circles, members, invite links and join requests"),
    ),
)]
pub struct ApiDoc;

/// Declares the `session_cookie` security scheme.
struct SessionCookie;

impl Modify for SessionCookie {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "session_cookie",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::with_description(
                SESSION_COOKIE,
                "The opaque session token set by the sign-in routes. HttpOnly: the web app never reads it.",
            ))),
        );
    }
}

/// The full document, routes included.
pub fn document() -> &'static utoipa::openapi::OpenApi {
    static DOCUMENT: OnceLock<utoipa::openapi::OpenApi> = OnceLock::new();
    DOCUMENT.get_or_init(|| crate::api_routes().into_openapi())
}

/// The document as pretty-printed JSON, as written by `api openapi`.
pub fn to_pretty_json() -> Result<String, serde_json::Error> {
    document().to_pretty_json()
}

pub(crate) async fn serve() -> Json<&'static utoipa::openapi::OpenApi> {
    Json(document())
}
