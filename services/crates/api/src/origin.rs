//! The app's public origin, and the CSRF check built on it (ADR-0024).
//!
//! Two independent defences stop another site from making a signed-in browser change
//! anything: the session cookie is `SameSite=Strict`, and every request that is not a
//! `GET` or `HEAD` must carry an `Origin` header equal to `PUBLIC_ORIGIN`. Browsers always
//! send `Origin` on such requests and a page can't forge it; a missing header is refused
//! too, so a non-browser client must state it explicitly.

use std::fmt;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use http::header::ORIGIN;
use http::{Method, Uri};

use crate::error::{ApiError, ErrorCode};

/// `scheme://host[:port]` as browsers serialize it in the `Origin` header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicOrigin(String);

impl PublicOrigin {
    /// From an absolute `https` URI without a path (validated by the config). The default
    /// port is dropped, as browsers do.
    pub fn from_uri(uri: &Uri) -> Option<Self> {
        let scheme = uri.scheme_str()?.to_ascii_lowercase();
        let authority = uri.authority()?;
        let host = authority.host().to_ascii_lowercase();
        let origin = match (scheme.as_str(), authority.port_u16()) {
            ("https", Some(443)) | ("http", Some(80)) | (_, None) => format!("{scheme}://{host}"),
            (_, Some(port)) => format!("{scheme}://{host}:{port}"),
        };
        Some(Self(origin))
    }

    /// The origin, e.g. `https://localhost:8443`.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// An absolute URL on this origin; `path_and_query` starts with `/`.
    pub fn url(&self, path_and_query: &str) -> String {
        format!("{}{path_and_query}", self.0)
    }

    /// True when a request's `Origin` header names this origin exactly.
    pub fn matches(&self, header: &[u8]) -> bool {
        header.eq_ignore_ascii_case(self.0.as_bytes())
    }
}

impl fmt::Display for PublicOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Middleware: refuses `403 bad_origin` for any method but `GET` and `HEAD` unless
/// `Origin` is the app's own.
pub async fn require_same_origin(
    State(origin): State<PublicOrigin>,
    request: Request,
    next: Next,
) -> Response {
    let safe = matches!(*request.method(), Method::GET | Method::HEAD);
    let same_origin = request
        .headers()
        .get(ORIGIN)
        .is_some_and(|value| origin.matches(value.as_bytes()));
    if safe || same_origin {
        next.run(request).await
    } else {
        ApiError::new(ErrorCode::BadOrigin).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(uri: &'static str) -> PublicOrigin {
        PublicOrigin::from_uri(&Uri::from_static(uri)).unwrap()
    }

    #[test]
    fn origins_are_serialized_like_browsers_do() {
        assert_eq!(
            origin("https://localhost:8443/").as_str(),
            "https://localhost:8443"
        );
        assert_eq!(
            origin("https://App.Example.TEST").as_str(),
            "https://app.example.test"
        );
        assert_eq!(
            origin("https://app.example.test:443").as_str(),
            "https://app.example.test"
        );
        assert_eq!(
            origin("https://localhost:8443").url("/fr/auth/enroll?token=t"),
            "https://localhost:8443/fr/auth/enroll?token=t"
        );
    }

    #[test]
    fn only_the_exact_origin_matches() {
        let app = origin("https://localhost:8443");
        assert!(app.matches(b"https://localhost:8443"));
        assert!(app.matches(b"HTTPS://LOCALHOST:8443"));
        for other in [
            &b"https://localhost"[..],
            b"http://localhost:8443",
            b"https://localhost:8443/",
            b"https://localhost:8443.evil.test",
            b"https://evil.test",
            b"null",
            b"",
        ] {
            assert!(!app.matches(other), "{}", String::from_utf8_lossy(other));
        }
    }
}
