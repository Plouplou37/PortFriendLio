//! `worker` binary: `worker [serve]`, `worker healthcheck`.

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use pfl_worker::{SERVICE, VERSION, WorkerConfig};

#[derive(Debug, Parser)]
#[command(name = "worker", version, about = "PortFriendLio outbox worker")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the outbox consumer and serve the health endpoint (the default).
    Serve,
    /// Probe the local `GET /health`; exit 0 when healthy, 1 otherwise.
    Healthcheck,
}

fn main() -> ExitCode {
    match Cli::parse().command.unwrap_or(Command::Serve) {
        Command::Serve => pfl_platform::run_service(SERVICE, VERSION, |env| async move {
            let config = WorkerConfig::from_env(&env)?;
            pfl_worker::serve(config, pfl_platform::shutdown_signal()).await
        }),
        Command::Healthcheck => {
            pfl_platform::run_healthcheck(pfl_worker::config::DEFAULT_PORT, "/health")
        }
    }
}
