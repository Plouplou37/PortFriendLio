//! Bearer authentication of internal calls.
//!
//! Sharing the `sandbox` network is not trust (`docs/SERVICE_CONTRACTS.md` §1): every
//! call must present `Authorization: Bearer <INTERNAL_TOKEN>`.
//!
//! The presented token and the expected one are both hashed with SHA-256 and the digests
//! compared with [`subtle::ConstantTimeEq`]. Comparing fixed-size digests in constant time
//! means the response time reveals neither how many leading bytes matched nor the
//! token's length.

use std::fmt;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse as _, Response};
use http::header::{AUTHORIZATION, WWW_AUTHENTICATE};
use http::{HeaderValue, StatusCode};
use pfl_platform::http::error_response;
use secrecy::{ExposeSecret as _, SecretString};
use sha2::{Digest as _, Sha256};
use subtle::ConstantTimeEq as _;

/// Verifies presented bearer tokens against the expected one. Keeps only its digest.
#[derive(Clone)]
pub struct BearerToken {
    digest: Arc<[u8; 32]>,
}

impl BearerToken {
    /// Remembers the digest of the expected token.
    pub fn new(expected: &SecretString) -> Self {
        Self {
            digest: Arc::new(Sha256::digest(expected.expose_secret().as_bytes()).into()),
        }
    }

    /// Whether `presented` is the expected token, in constant time.
    pub fn verify(&self, presented: &[u8]) -> bool {
        let digest: [u8; 32] = Sha256::digest(presented).into();
        digest.as_slice().ct_eq(self.digest.as_slice()).into()
    }
}

impl fmt::Debug for BearerToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BearerToken([REDACTED])")
    }
}

/// The credentials of an `Authorization: Bearer <token>` header. The scheme is
/// case-insensitive (RFC 9110 §11.1).
fn bearer_credentials(value: &HeaderValue) -> Option<&[u8]> {
    let value = value.as_bytes();
    let space = value.iter().position(|&byte| byte == b' ')?;
    let (scheme, rest) = value.split_at(space);
    let token = rest.trim_ascii();
    (scheme.eq_ignore_ascii_case(b"bearer") && !token.is_empty()).then_some(token)
}

/// Middleware: lets the request through only with the right bearer token, before the
/// body is read.
pub async fn require_bearer(
    State(expected): State<BearerToken>,
    request: Request,
    next: Next,
) -> Response {
    let authorized = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(bearer_credentials)
        .is_some_and(|token| expected.verify(token));
    if authorized {
        next.run(request).await
    } else {
        tracing::warn!("rejected an internal call without a valid bearer token");
        unauthorized()
    }
}

fn unauthorized() -> Response {
    let mut response = error_response(StatusCode::UNAUTHORIZED, "unauthorized").into_response();
    response
        .headers_mut()
        .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn only_the_exact_token_verifies() {
        let expected = BearerToken::new(&SecretString::from(TOKEN));
        assert!(expected.verify(TOKEN.as_bytes()));
        for wrong in [
            "",
            "0123456789abcdef0123456789abcdeF",
            "0123456789abcdef",
            &format!("{TOKEN}0"),
        ] {
            assert!(!expected.verify(wrong.as_bytes()), "{wrong:?} verified");
        }
    }

    #[test]
    fn the_bearer_scheme_is_parsed_strictly() {
        let parse = |raw: &'static str| {
            bearer_credentials(&HeaderValue::from_static(raw)).map(<[u8]>::to_vec)
        };
        assert_eq!(parse("Bearer abc"), Some(b"abc".to_vec()));
        assert_eq!(parse("bearer  abc "), Some(b"abc".to_vec()));
        assert_eq!(parse("Basic abc"), None);
        assert_eq!(parse("Bearer"), None);
        assert_eq!(parse("Bearer "), None);
        assert_eq!(parse("Bearerabc"), None);
    }

    #[test]
    fn debug_output_hides_the_digest() {
        let expected = BearerToken::new(&SecretString::from(TOKEN));
        assert_eq!(format!("{expected:?}"), "BearerToken([REDACTED])");
    }
}
