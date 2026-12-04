//! `api` binary: `api [serve]`, `api openapi`, `api healthcheck`.

use std::io::Write as _;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use pfl_api::{ApiConfig, SERVICE, VERSION};

#[derive(Debug, Parser)]
#[command(name = "api", version, about = "PortFriendLio HTTP API")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Apply migrations and serve HTTP (the default).
    Serve,
    /// Print the OpenAPI document to stdout.
    Openapi,
    /// Probe the local `GET /api/health`; exit 0 when healthy, 1 otherwise.
    Healthcheck,
}

fn main() -> ExitCode {
    match Cli::parse().command.unwrap_or(Command::Serve) {
        Command::Serve => pfl_platform::run_service(SERVICE, VERSION, |env| async move {
            let config = ApiConfig::from_env(&env)?;
            pfl_api::serve(config, pfl_platform::shutdown_signal()).await
        }),
        Command::Openapi => print_openapi(),
        Command::Healthcheck => {
            pfl_platform::run_healthcheck(pfl_api::config::DEFAULT_PORT, "/api/health")
        }
    }
}

fn print_openapi() -> ExitCode {
    let written = pfl_api::openapi::to_pretty_json()
        .map_err(std::io::Error::other)
        .and_then(|json| writeln!(std::io::stdout().lock(), "{json}"));
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(
                std::io::stderr(),
                "could not write the OpenAPI document: {error}"
            );
            ExitCode::FAILURE
        }
    }
}
