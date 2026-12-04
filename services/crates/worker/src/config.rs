//! `worker` configuration, read once at startup. Any problem stops the process before it
//! claims a single job.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use pfl_crypto::{KeyVersion, MasterKey};
use pfl_platform::config::{self, ConfigError, EnvSource};
use secrecy::SecretString;

/// Default port, as in `docs/SERVICE_CONTRACTS.md`.
pub const DEFAULT_PORT: u16 = 8081;

/// Everything the worker needs from its environment.
#[derive(Debug)]
pub struct WorkerConfig {
    /// `BIND_ADDR`, for the health endpoint.
    pub bind_addr: SocketAddr,
    /// `DATABASE_URL` or `DATABASE_URL_FILE`.
    pub database_url: SecretString,
    /// Loaded from `APP_MASTER_KEY_FILE`. Handlers that read amounts (wave 2) unwrap the
    /// owner's data key with it; loading it at startup catches a bad key before any job runs.
    pub master_key: Arc<MasterKey>,
}

impl WorkerConfig {
    /// Reads and validates the configuration.
    pub fn from_env(env: &impl EnvSource) -> Result<Self, ConfigError> {
        // The master key is file-only: environment variables leak through `docker inspect`,
        // `/proc` and crash reports. `pfl-platform` must not depend on `pfl-crypto` (the
        // importer uses it), so this loader is repeated in `pfl-api` on purpose.
        config::forbid(env, &["APP_MASTER_KEY"])?;
        let key_path = config::path(env, "APP_MASTER_KEY_FILE")
            .ok_or_else(|| ConfigError::Missing("APP_MASTER_KEY_FILE".to_owned()))?;

        Ok(Self {
            bind_addr: pfl_platform::bind_addr(env, DEFAULT_PORT)?,
            database_url: config::required_secret(env, "DATABASE_URL")?,
            master_key: Arc::new(load_master_key(&key_path)?),
        })
    }
}

fn load_master_key(path: &Path) -> Result<MasterKey, ConfigError> {
    MasterKey::from_file(KeyVersion::INITIAL, path)
        .map_err(|error| ConfigError::invalid("APP_MASTER_KEY_FILE", error))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::Write as _;

    use super::*;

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
        ])
    }

    #[test]
    fn contract_defaults_apply() {
        let key = key_file();
        let config = WorkerConfig::from_env(&base_env(&key)).unwrap();
        assert_eq!(config.bind_addr.to_string(), "0.0.0.0:8081");
    }

    #[test]
    fn database_url_is_required() {
        let key = key_file();
        let mut env = base_env(&key);
        env.remove("DATABASE_URL");
        assert!(matches!(
            WorkerConfig::from_env(&env),
            Err(ConfigError::Missing(_))
        ));
    }

    #[test]
    fn master_key_must_come_from_a_valid_file() {
        let key = key_file();
        let mut env = base_env(&key);
        env.insert("APP_MASTER_KEY", TEST_KEY_B64.to_owned());
        assert!(WorkerConfig::from_env(&env).is_err());

        let mut env = base_env(&key);
        env.remove("APP_MASTER_KEY_FILE");
        assert!(matches!(
            WorkerConfig::from_env(&env),
            Err(ConfigError::Missing(_))
        ));

        let mut short = tempfile::NamedTempFile::new().unwrap();
        writeln!(short, "dG9vIHNob3J0").unwrap();
        let error = WorkerConfig::from_env(&base_env(&short)).unwrap_err();
        assert!(error.to_string().contains("APP_MASTER_KEY_FILE"));
    }

    #[test]
    fn debug_output_hides_every_secret() {
        let key = key_file();
        let rendered = format!("{:?}", WorkerConfig::from_env(&base_env(&key)).unwrap());
        assert!(!rendered.contains("postgres://"));
        assert!(!rendered.contains(TEST_KEY_B64));
    }
}
