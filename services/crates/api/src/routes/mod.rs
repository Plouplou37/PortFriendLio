//! Every business route, grouped by area. Each module exposes `router()`, an
//! `OpenApiRouter` built with `utoipa_axum::routes!`, so a route can't be served without
//! appearing in the OpenAPI document (and in the authorization matrix test).

pub mod account;
pub mod auth;
pub mod circles;
pub mod invites;

use utoipa_axum::router::OpenApiRouter;

use crate::AppState;

/// All business routes.
pub(crate) fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .merge(auth::router())
        .merge(account::router())
        .merge(invites::router())
        .merge(circles::router())
}
