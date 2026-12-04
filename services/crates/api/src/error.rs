//! Errors as the API reports them: an HTTP status and a stable code,
//! `{"error":"<code>"}`, and nothing else. Errors never echo input or internals.
//!
//! Handlers return `Result<T, ApiError>`. Request bodies and path parameters go through
//! [`ApiJson`] and [`ApiPath`], so a malformed request gets one of these codes too
//! instead of axum's plain-text rejections.

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::response::{IntoResponse, Response};
use axum::{Json, RequestPartsExt as _};
use http::header::SET_COOKIE;
use http::request::Parts;
use http::{HeaderValue, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use utoipa::ToSchema;

/// Every error code the API returns. The web client switches on these, so a code, once
/// published, keeps its meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// 400: the body is not valid JSON for this route, or a field breaks its rules.
    InvalidRequest,
    /// 400: a one-time link (magic link, enrollment, invite) is unknown, expired or used.
    /// The same answer in every case, so it reveals nothing.
    InvalidToken,
    /// 400: a TOTP or recovery code is wrong, or already used.
    InvalidCode,
    /// 400: a WebAuthn response failed verification.
    InvalidCredential,
    /// 401: no session of the kind this route needs.
    Unauthenticated,
    /// 403: a sensitive action, and the last re-authentication is older than 10 minutes.
    ReauthenticationRequired,
    /// 403: a state-changing request whose `Origin` header is not the app's own.
    BadOrigin,
    /// 403: a member of the circle without the role this action needs.
    Forbidden,
    /// 404: unknown, or not visible to the caller (no existence leak).
    NotFound,
    /// 405: a known route called with the wrong method.
    MethodNotAllowed,
    /// 409: the change conflicts with the current state (e.g. a request already decided).
    Conflict,
    /// 409: the change would leave a circle without an admin.
    LastAdmin,
    /// 415: the body is not `application/json`.
    UnsupportedMediaType,
    /// 429: too many attempts; try again later.
    RateLimited,
    /// 500: an unexpected failure, logged on the server.
    Internal,
    /// 501: the route is part of the contract but not built yet.
    NotImplemented,
}

impl ErrorCode {
    /// The HTTP status that goes with the code.
    pub const fn status(self) -> StatusCode {
        match self {
            Self::InvalidRequest
            | Self::InvalidToken
            | Self::InvalidCode
            | Self::InvalidCredential => StatusCode::BAD_REQUEST,
            Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::ReauthenticationRequired | Self::BadOrigin | Self::Forbidden => {
                StatusCode::FORBIDDEN
            }
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            Self::Conflict | Self::LastAdmin => StatusCode::CONFLICT,
            Self::UnsupportedMediaType => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
            Self::NotImplemented => StatusCode::NOT_IMPLEMENTED,
        }
    }
}

/// The body of every error response.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct ErrorBody {
    /// What went wrong, as a stable code.
    #[schema(example = "not_found")]
    pub error: ErrorCode,
}

/// An error response. Converting a database error logs it and answers `internal`.
#[derive(Debug, Clone)]
pub struct ApiError {
    code: ErrorCode,
    set_cookie: Option<HeaderValue>,
}

impl ApiError {
    /// An error with this code.
    pub const fn new(code: ErrorCode) -> Self {
        Self {
            code,
            set_cookie: None,
        }
    }

    /// Also sends this `Set-Cookie` header (e.g. to clear a dead session cookie).
    #[must_use]
    pub fn with_cookie(mut self, set_cookie: HeaderValue) -> Self {
        self.set_cookie = Some(set_cookie);
        self
    }

    /// The code.
    pub const fn code(&self) -> ErrorCode {
        self.code
    }

    /// `501 not_implemented`, for routes of the contract that are not built yet.
    pub const fn not_implemented() -> Self {
        Self::new(ErrorCode::NotImplemented)
    }
}

impl From<ErrorCode> for ApiError {
    fn from(code: ErrorCode) -> Self {
        Self::new(code)
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        // The message names a constraint or a table, never row values (those are in the
        // error's `detail`, which is not displayed).
        tracing::error!(%error, "database error");
        Self::new(ErrorCode::Internal)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut response =
            (self.code.status(), Json(ErrorBody { error: self.code })).into_response();
        if let Some(cookie) = self.set_cookie {
            response.headers_mut().append(SET_COOKIE, cookie);
        }
        response
    }
}

/// `axum::Json`, answering `400 invalid_request` (or `415 unsupported_media_type`)
/// instead of axum's plain-text rejections.
#[derive(Debug, Clone, Copy, Default)]
pub struct ApiJson<T>(pub T);

impl<T, S> FromRequest<S> for ApiJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(request, state).await {
            Ok(Json(value)) => Ok(Self(value)),
            Err(JsonRejection::MissingJsonContentType(_)) => {
                Err(ErrorCode::UnsupportedMediaType.into())
            }
            Err(_) => Err(ErrorCode::InvalidRequest.into()),
        }
    }
}

/// `axum::extract::Path`, answering `404 not_found` for a malformed id: an id that
/// can't exist is simply not found.
#[derive(Debug, Clone, Copy, Default)]
pub struct ApiPath<T>(pub T);

impl<T, S> FromRequestParts<S> for ApiPath<T>
where
    T: DeserializeOwned + Send + 'static,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extract::<axum::extract::Path<T>>()
            .await
            .map(|axum::extract::Path(value)| Self(value))
            .map_err(|_: PathRejection| ErrorCode::NotFound.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_serialize_as_snake_case_with_their_status() {
        for (code, text, status) in [
            (ErrorCode::InvalidRequest, "invalid_request", 400),
            (ErrorCode::InvalidToken, "invalid_token", 400),
            (ErrorCode::Unauthenticated, "unauthenticated", 401),
            (
                ErrorCode::ReauthenticationRequired,
                "reauthentication_required",
                403,
            ),
            (ErrorCode::BadOrigin, "bad_origin", 403),
            (ErrorCode::Forbidden, "forbidden", 403),
            (ErrorCode::NotFound, "not_found", 404),
            (ErrorCode::LastAdmin, "last_admin", 409),
            (
                ErrorCode::UnsupportedMediaType,
                "unsupported_media_type",
                415,
            ),
            (ErrorCode::RateLimited, "rate_limited", 429),
            (ErrorCode::NotImplemented, "not_implemented", 501),
        ] {
            assert_eq!(serde_json::to_value(code).unwrap(), text);
            assert_eq!(code.status().as_u16(), status, "{text}");
        }
    }
}
