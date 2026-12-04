//! Runtime plumbing shared by the `api`, `worker` and `importer` binaries.
//!
//! It holds nothing business-related and depends on neither the database nor the
//! encryption keys, so the sandboxed `importer` can use it.

pub mod config;
pub mod healthcheck;
pub mod http;
pub mod telemetry;

use std::fmt::Display;
use std::io::Write as _;
use std::net::SocketAddr;
use std::process::ExitCode;

use config::{ConfigError, EnvSource, ProcessEnv};
use telemetry::TelemetryConfig;

/// Runs a service: installs telemetry, runs `entry` on a multi-threaded Tokio runtime,
/// logs the outcome and turns it into the process exit code.
///
/// The runtime is shut down before the telemetry guard is dropped, so the last spans are
/// flushed after every task has finished.
pub fn run_service<F, Fut, E>(service: &'static str, version: &'static str, entry: F) -> ExitCode
where
    F: FnOnce(ProcessEnv) -> Fut,
    Fut: Future<Output = Result<(), E>>,
    E: Display,
{
    let telemetry = match TelemetryConfig::from_env(&ProcessEnv, service, version)
        .map_err(|error| error.to_string())
        .and_then(|config| telemetry::init(&config).map_err(|error| error.to_string()))
    {
        Ok(guard) => guard,
        Err(reason) => {
            // No subscriber yet: stderr is the only place this can go.
            let _ = writeln!(
                std::io::stderr(),
                "{service}: telemetry setup failed: {reason}"
            );
            return ExitCode::FAILURE;
        }
    };
    install_panic_hook();
    tracing::info!(service, version, "starting");

    let outcome = tokio::runtime::Runtime::new()
        .map_err(|error| format!("could not start the async runtime: {error}"))
        .and_then(|runtime| {
            runtime
                .block_on(entry(ProcessEnv))
                .map_err(|error| format!("{error:#}"))
        });
    let code = match outcome {
        Ok(()) => {
            tracing::info!(service, "stopped");
            ExitCode::SUCCESS
        }
        Err(error) => {
            tracing::error!(service, %error, "exiting after a fatal error");
            ExitCode::FAILURE
        }
    };
    drop(telemetry);
    code
}

/// Routes panics through `tracing`, so they reach the JSON logs like everything else.
///
/// Only the location is logged: a panic message can quote request data or amounts
/// (ADR-0018). The HTTP layer turns a handler panic into a `500` separately.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map_or_else(|| "unknown".to_owned(), ToString::to_string);
        tracing::error!(%location, "panic");
    }));
}

/// Implements the `healthcheck` subcommand: probes `path` on the port from `BIND_ADDR`.
pub fn run_healthcheck(default_port: u16, path: &str) -> ExitCode {
    match bind_addr(&ProcessEnv, default_port) {
        Ok(bind) => healthcheck::run(bind, path),
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "healthcheck failed: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Reads `BIND_ADDR`, falling back to the service's default port on all interfaces.
pub fn bind_addr(env: &impl EnvSource, default_port: u16) -> Result<SocketAddr, ConfigError> {
    config::parse_or(
        env,
        "BIND_ADDR",
        SocketAddr::from(([0, 0, 0, 0], default_port)),
    )
}

/// Resolves when the process is asked to stop (SIGTERM from Docker, or Ctrl-C).
///
/// If a signal handler cannot be installed, that signal is simply never observed;
/// it must not trigger an immediate shutdown.
pub async fn shutdown_signal() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received, draining");
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[test]
    fn bind_addr_defaults_to_all_interfaces() {
        let env: HashMap<&str, &str> = HashMap::new();
        assert_eq!(bind_addr(&env, 8090).unwrap().to_string(), "0.0.0.0:8090");
        let env = HashMap::from([("BIND_ADDR", "127.0.0.1:9000")]);
        assert_eq!(bind_addr(&env, 8090).unwrap().to_string(), "127.0.0.1:9000");
    }
}
