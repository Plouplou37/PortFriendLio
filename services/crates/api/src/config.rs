//! `api` configuration, read once at startup. Any problem stops the process before it
//! serves a single request.
//!
//! Each subcommand reads only what it needs: `api migrate` never sees the master key,
//! and `api admin` never sees the internal token.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use http::Uri;
use pfl_crypto::{KeyVersion, MasterKey};
use pfl_platform::config::{self, ConfigError, EnvSource};
use secrecy::SecretString;

use crate::origin::PublicOrigin;

/// Default port, as in `docs/SERVICE_CONTRACTS.md`.
pub const DEFAULT_PORT: u16 = 8080;

/// Everything `api serve` needs from its environment.
#[derive(Debug)]
pub struct ApiConfig {
    /// `BIND_ADDR`.
    pub bind_addr: SocketAddr,
    /// `DATABASE_URL` or `DATABASE_URL_FILE`: the `pfl_api` role.
    pub database_url: SecretString,
    /// Loaded from `APP_MASTER_KEY_FILE`; wraps every user's data key (ADR-0007).
    pub master_key: Arc<MasterKey>,
    /// `INTERNAL_TOKEN` or `INTERNAL_TOKEN_FILE`; authenticates calls to the importer.
    pub internal_token: SecretString,
    /// `IMPORTER_URL`, the sandboxed importer's base URL.
    pub importer_url: Uri,
    /// `PUBLIC_ORIGIN`, the only origin browsers reach the app from.
    pub public_origin: PublicOrigin,
}

impl ApiConfig {
    /// Reads and validates the configuration.
    pub fn from_env(env: &impl EnvSource) -> Result<Self, ConfigError> {
        Ok(Self {
            bind_addr: pfl_platform::bind_addr(env, DEFAULT_PORT)?,
            database_url: config::required_secret(env, "DATABASE_URL")?,
            master_key: Arc::new(master_key(env)?),
            internal_token: config::internal_token(env)?,
            importer_url: importer_url(env)?,
            public_origin: public_origin(env)?,
        })
    }
}

/// What `api migrate` needs: the `pfl_migrator` role's URL, nothing else.
#[derive(Debug)]
pub struct MigrateConfig {
    /// `DATABASE_URL` or `DATABASE_URL_FILE`: the `pfl_migrator` role.
    pub database_url: SecretString,
}

impl MigrateConfig {
    /// Reads and validates the configuration.
    pub fn from_env(env: &impl EnvSource) -> Result<Self, ConfigError> {
        Ok(Self {
            database_url: config::required_secret(env, "DATABASE_URL")?,
        })
    }
}

/// What `api admin …` needs: the database (as `pfl_api`), the master key to give a new
/// account its data key, and the public origin to build links.
#[derive(Debug)]
pub struct AdminConfig {
    /// `DATABASE_URL` or `DATABASE_URL_FILE`: the `pfl_api` role.
    pub database_url: SecretString,
    /// Loaded from `APP_MASTER_KEY_FILE`.
    pub master_key: Arc<MasterKey>,
    /// `PUBLIC_ORIGIN`.
    pub public_origin: PublicOrigin,
}

impl AdminConfig {
    /// Reads and validates the configuration.
    pub fn from_env(env: &impl EnvSource) -> Result<Self, ConfigError> {
        Ok(Self {
            database_url: config::required_secret(env, "DATABASE_URL")?,
            master_key: Arc::new(master_key(env)?),
            public_origin: public_origin(env)?,
        })
    }
}

/// The master key, from `APP_MASTER_KEY_FILE` only: environment variables leak through
/// `docker inspect`, `/proc` and crash reports.
fn master_key(env: &impl EnvSource) -> Result<MasterKey, ConfigError> {
    config::forbid(env, &["APP_MASTER_KEY"])?;
    let key_path = config::path(env, "APP_MASTER_KEY_FILE")
        .ok_or_else(|| ConfigError::Missing("APP_MASTER_KEY_FILE".to_owned()))?;
    load_master_key(&key_path)
}

fn load_master_key(path: &Path) -> Result<MasterKey, ConfigError> {
    MasterKey::from_file(KeyVersion::INITIAL, path)
        .map_err(|error| ConfigError::invalid("APP_MASTER_KEY_FILE", error))
}

fn importer_url(env: &impl EnvSource) -> Result<Uri, ConfigError> {
    let uri: Uri = config::parse_or(
        env,
        "IMPORTER_URL",
        Uri::from_static("http://importer:8090"),
    )?;
    match (uri.scheme_str(), uri.authority()) {
        (Some("http" | "https"), Some(_)) => Ok(uri),
        _ => Err(ConfigError::invalid(
            "IMPORTER_URL",
            "expected an absolute http(s) URL",
        )),
    }
}

fn public_origin(env: &impl EnvSource) -> Result<PublicOrigin, ConfigError> {
    let uri: Uri = config::parse_or(
        env,
        "PUBLIC_ORIGIN",
        Uri::from_static("https://localhost:8443"),
    )?;
    let is_origin = uri.scheme_str() == Some("https")
        && uri.authority().is_some_and(|a| !a.as_str().contains('@'))
        && uri.path_and_query().is_none_or(|p| p.as_str() == "/");
    is_origin
        .then(|| PublicOrigin::from_uri(&uri))
        .flatten()
        .ok_or_else(|| {
            ConfigError::invalid(
                "PUBLIC_ORIGIN",
                "expected an https origin such as https://localhost:8443 (no path, no user info)",
            )
        })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::Write as _;

    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";
    // 32 bytes of 0x2a in standard base64: a throwaway test key, never used anywhere real.
    const TEST_KEY_B64: &str = "KioqKioqKioqKioqKioqKioqKioqKioqKioqKioqKio=";

    fn key_file() -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        writeln!(file, "{TEST_KEY_B64}").unwrap();
        file
    }

    fn base_env(key: &tempfile::NamedTempFile) -> HashMap<&'static str, String> {
        HashMap::from([
            ("DATABASE_URL", "postgres://pfl@postgres/pfl".to_owned()),
            ("APP_MASTER_KEY_FILE", key.path().display().to_string()),
            ("INTERNAL_TOKEN", TOKEN.to_owned()),
        ])
    }

    #[test]
    fn contract_defaults_apply() {
        let key = key_file();
        let config = ApiConfig::from_env(&base_env(&key)).unwrap();
        assert_eq!(config.bind_addr.to_string(), "0.0.0.0:8080");
        assert_eq!(config.importer_url, "http://importer:8090/");
        assert_eq!(config.public_origin.as_str(), "https://localhost:8443");
    }

    #[test]
    fn master_key_must_come_from_a_file() {
        let key = key_file();
        let mut env = base_env(&key);
        env.insert("APP_MASTER_KEY", TEST_KEY_B64.to_owned());
        assert!(ApiConfig::from_env(&env).is_err());

        let mut env = base_env(&key);
        env.remove("APP_MASTER_KEY_FILE");
        assert!(matches!(
            ApiConfig::from_env(&env),
            Err(ConfigError::Missing(_))
        ));
    }

    #[test]
    fn invalid_master_key_is_refused() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        writeln!(file, "dG9vIHNob3J0").unwrap();
        let env = base_env(&file);
        let error = ApiConfig::from_env(&env).unwrap_err();
        assert!(error.to_string().contains("APP_MASTER_KEY_FILE"));
    }

    #[test]
    fn origins_and_urls_are_validated() {
        let key = key_file();
        for (name, value) in [
            ("PUBLIC_ORIGIN", "http://localhost:8443"),
            ("PUBLIC_ORIGIN", "https://localhost:8443/app"),
            ("PUBLIC_ORIGIN", "https://user@localhost:8443"),
            ("IMPORTER_URL", "importer:8090"),
            ("IMPORTER_URL", "ftp://importer"),
        ] {
            let mut env = base_env(&key);
            env.insert(name, value.to_owned());
            assert!(
                ApiConfig::from_env(&env).is_err(),
                "{name}={value} was accepted"
            );
        }
    }

    #[test]
    fn each_subcommand_reads_only_what_it_needs() {
        // `api migrate`: the database URL is all it gets, and all it needs.
        let migrate = HashMap::from([("DATABASE_URL", "postgres://pfl_migrator@postgres/pfl")]);
        assert!(MigrateConfig::from_env(&migrate).is_ok());
        assert!(matches!(
            MigrateConfig::from_env(&HashMap::<&str, &str>::new()),
            Err(ConfigError::Missing(_))
        ));

        // `api admin`: no internal token needed, but the master key is.
        let key = key_file();
        let mut admin = base_env(&key);
        admin.remove("INTERNAL_TOKEN");
        let config = AdminConfig::from_env(&admin).unwrap();
        assert_eq!(config.public_origin.as_str(), "https://localhost:8443");
        admin.remove("APP_MASTER_KEY_FILE");
        assert!(AdminConfig::from_env(&admin).is_err());
    }

    #[test]
    fn debug_output_hides_every_secret() {
        let key = key_file();
        let config = ApiConfig::from_env(&base_env(&key)).unwrap();
        let rendered = format!("{config:?}");
        assert!(!rendered.contains(TOKEN));
        assert!(!rendered.contains("postgres://"));
        assert!(!rendered.contains(TEST_KEY_B64));
    }
}
