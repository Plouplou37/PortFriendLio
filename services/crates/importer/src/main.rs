//! `importer` binary: `importer [serve]`, `importer healthcheck`.

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use pfl_importer::{ImporterConfig, SERVICE, VERSION};

#[derive(Debug, Parser)]
#[command(
    name = "importer",
    version,
    about = "PortFriendLio sandboxed file reader"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Serve HTTP (the default).
    Serve,
    /// Probe the local `GET /health`; exit 0 when healthy, 1 otherwise.
    Healthcheck,
}

fn main() -> ExitCode {
    match Cli::parse().command.unwrap_or(Command::Serve) {
        Command::Serve => pfl_platform::run_service(SERVICE, VERSION, |env| async move {
            let config = ImporterConfig::from_env(&env)?;
            pfl_importer::serve(config, pfl_platform::shutdown_signal()).await
        }),
        Command::Healthcheck => {
            pfl_platform::run_healthcheck(pfl_importer::config::DEFAULT_PORT, "/health")
        }
    }
}
