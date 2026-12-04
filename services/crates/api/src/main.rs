//! `api` binary: `api [serve]`, `api migrate`, `api admin create-founder`, `api openapi`,
//! `api healthcheck`.

use std::io::Write as _;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use pfl_api::{AdminConfig, ApiConfig, MigrateConfig, SERVICE, VERSION};
use pfl_db::Locale;
use pfl_platform::config::ProcessEnv;

#[derive(Debug, Parser)]
#[command(name = "api", version, about = "PortFriendLio HTTP API")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Serve HTTP as `pfl_api` (the default). Never migrates.
    Serve,
    /// Apply pending database migrations as `pfl_migrator`, then exit (the `migrate` job).
    Migrate,
    /// Operator commands, run on the server.
    Admin {
        #[command(subcommand)]
        command: AdminCommand,
    },
    /// Print the OpenAPI document to stdout.
    Openapi,
    /// Probe the local `GET /api/health`; exit 0 when healthy, 1 otherwise.
    Healthcheck,
}

#[derive(Debug, Subcommand)]
enum AdminCommand {
    /// Create the founder's account on an empty installation and print a one-time
    /// enrollment link (24 hours). Run again before enrollment to get a fresh link.
    CreateFounder {
        /// The founder's email address.
        #[arg(long)]
        email: String,
        /// The name their circles will see.
        #[arg(long)]
        display_name: String,
        /// Language of the app and the emails.
        #[arg(long, value_enum, default_value_t = LocaleArg::Fr)]
        locale: LocaleArg,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum LocaleArg {
    Fr,
    En,
}

impl From<LocaleArg> for Locale {
    fn from(value: LocaleArg) -> Self {
        match value {
            LocaleArg::Fr => Self::Fr,
            LocaleArg::En => Self::En,
        }
    }
}

fn main() -> ExitCode {
    match Cli::parse().command.unwrap_or(Command::Serve) {
        Command::Serve => pfl_platform::run_service(SERVICE, VERSION, |env| async move {
            let config = ApiConfig::from_env(&env)?;
            pfl_api::serve(config, pfl_platform::shutdown_signal()).await
        }),
        Command::Migrate => pfl_platform::run_service("migrate", VERSION, |env| async move {
            let config = MigrateConfig::from_env(&env)?;
            pfl_api::migrate(config).await
        }),
        Command::Admin {
            command:
                AdminCommand::CreateFounder {
                    email,
                    display_name,
                    locale,
                },
        } => create_founder(&email, &display_name, locale.into()),
        Command::Openapi => print_openapi(),
        Command::Healthcheck => {
            pfl_platform::run_healthcheck(pfl_api::config::DEFAULT_PORT, "/api/health")
        }
    }
}

/// Runs without the JSON telemetry of the services: an operator reads this output, and
/// the link must stand out. Nothing here is logged.
fn create_founder(email: &str, display_name: &str, locale: Locale) -> ExitCode {
    let outcome = tokio::runtime::Runtime::new()
        .map_err(|error| format!("could not start the async runtime: {error}"))
        .and_then(|runtime| {
            runtime.block_on(async {
                let config = AdminConfig::from_env(&ProcessEnv).map_err(|e| e.to_string())?;
                let settings = pfl_db::PoolSettings {
                    max_connections: 1,
                    ..pfl_db::PoolSettings::new("pfl-admin")
                };
                let db = pfl_db::connect(
                    &config.database_url,
                    &settings,
                    std::time::Duration::from_secs(30),
                )
                .await
                .map_err(|e| e.to_string())?;
                let founder = pfl_api::admin::create_founder(
                    &db,
                    &config.master_key,
                    &config.public_origin,
                    email,
                    display_name,
                    locale,
                )
                .await
                .map_err(|e| e.to_string());
                db.close().await;
                founder
            })
        });
    match outcome {
        Ok(founder) => {
            let text = pfl_api::admin::instructions(&founder, email);
            match writeln!(std::io::stdout().lock(), "{text}") {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            }
        }
        Err(reason) => {
            let _ = writeln!(std::io::stderr(), "create-founder failed: {reason}");
            ExitCode::FAILURE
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
