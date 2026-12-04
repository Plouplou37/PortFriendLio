//! The `healthcheck` subcommand of every binary.
//!
//! Runtime images have no shell and no `curl`, so each binary can probe its own health
//! endpoint: `api healthcheck` exits 0 when `GET /api/health` on 127.0.0.1 answers 2xx
//! within [`PROBE_TIMEOUT`], and 1 otherwise. Docker and Compose call it as the
//! container health check (`docs/SERVICE_CONTRACTS.md` §2).

use std::io::Write as _;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::process::ExitCode;
use std::time::Duration;

use http::{Request, StatusCode, header};
use http_body_util::Empty;
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use tokio::net::TcpStream;

/// Deadline for the whole probe: connect, request and response headers.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// Why a probe failed.
#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    /// No answer within the deadline.
    #[error("no answer within {0:?}")]
    Timeout(Duration),
    /// The TCP connection failed.
    #[error("connection failed")]
    Connect(#[source] std::io::Error),
    /// The HTTP exchange failed.
    #[error("HTTP exchange failed")]
    Http(#[from] hyper::Error),
    /// The request could not be built.
    #[error("invalid probe request")]
    Request(#[from] http::Error),
    /// The service answered with a non-2xx status.
    #[error("unhealthy status {0}")]
    Status(StatusCode),
}

/// The address to probe for a service bound to `bind`: loopback when it listens on all
/// interfaces, the bound address otherwise.
pub fn probe_address(bind: SocketAddr) -> SocketAddr {
    let ip = match bind.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    SocketAddr::new(ip, bind.port())
}

/// Sends `GET path` to `address` over plain HTTP/1.1 and expects a 2xx status.
pub async fn probe(address: SocketAddr, path: &str, timeout: Duration) -> Result<(), ProbeError> {
    tokio::time::timeout(timeout, async {
        let stream = TcpStream::connect(address)
            .await
            .map_err(ProbeError::Connect)?;
        let (mut sender, connection) =
            hyper::client::conn::http1::handshake(TokioIo::new(stream)).await?;
        let connection = tokio::spawn(connection);
        let request = Request::get(path)
            .header(header::HOST, address.to_string())
            .body(Empty::<Bytes>::new())?;
        let status = sender.send_request(request).await?.status();
        connection.abort();
        if status.is_success() {
            Ok(())
        } else {
            Err(ProbeError::Status(status))
        }
    })
    .await
    .map_err(|_| ProbeError::Timeout(timeout))?
}

/// Runs a probe on a fresh single-threaded runtime and turns it into an exit code.
pub fn run(bind: SocketAddr, path: &str) -> ExitCode {
    let address = probe_address(bind);
    let outcome = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())
        .and_then(|runtime| {
            runtime
                .block_on(probe(address, path, PROBE_TIMEOUT))
                .map_err(|error| error.to_string())
        });
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            // Docker keeps this line in the container's health log.
            let _ = writeln!(std::io::stderr(), "healthcheck failed: {reason}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::routing::get;

    use super::*;

    async fn serve(router: Router) -> SocketAddr {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        address
    }

    #[test]
    fn probes_loopback_when_bound_to_all_interfaces() {
        assert_eq!(
            probe_address("0.0.0.0:8080".parse().unwrap()),
            "127.0.0.1:8080".parse::<SocketAddr>().unwrap()
        );
        assert_eq!(
            probe_address("[::]:8081".parse().unwrap()),
            "[::1]:8081".parse::<SocketAddr>().unwrap()
        );
        assert_eq!(
            probe_address("10.0.0.5:8090".parse().unwrap()),
            "10.0.0.5:8090".parse::<SocketAddr>().unwrap()
        );
    }

    #[tokio::test]
    async fn healthy_service_passes() {
        let address = serve(Router::new().route("/health", get(|| async { "ok" }))).await;
        probe(address, "/health", Duration::from_secs(2))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn any_2xx_passes() {
        let router = Router::new().route("/health", get(|| async { StatusCode::NO_CONTENT }));
        let address = serve(router).await;
        probe(address, "/health", PROBE_TIMEOUT).await.unwrap();
    }

    #[tokio::test]
    async fn a_service_that_never_answers_times_out() {
        let router = Router::new().route(
            "/health",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(10)).await;
                "late"
            }),
        );
        let address = serve(router).await;
        assert!(matches!(
            probe(address, "/health", Duration::from_millis(200)).await,
            Err(ProbeError::Timeout(_))
        ));
    }

    #[tokio::test]
    async fn non_2xx_fails() {
        let address = serve(Router::new()).await;
        assert!(matches!(
            probe(address, "/health", Duration::from_secs(2)).await,
            Err(ProbeError::Status(StatusCode::NOT_FOUND))
        ));
    }

    #[tokio::test]
    async fn closed_port_fails() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        assert!(
            probe(address, "/health", Duration::from_secs(2))
                .await
                .is_err()
        );
    }
}
