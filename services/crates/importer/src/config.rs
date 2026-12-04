//! `importer` configuration, read once at startup. Any problem stops the process before
//! it accepts a single file.

use std::net::SocketAddr;

use pfl_platform::config::{self, ConfigError, EnvSource};
use secrecy::SecretString;

/// Default port, as in `docs/SERVICE_CONTRACTS.md`.
pub const DEFAULT_PORT: u16 = 8090;

/// Variables that must never reach the importer. It parses untrusted files, so it holds
/// no database credentials and no key (ADR-0012): if one shows up, a Compose file is
/// wrong and the service refuses to start rather than run with it.
pub const FORBIDDEN_VARIABLES: [&str; 4] = [
    "DATABASE_URL",
    "DATABASE_URL_FILE",
    "APP_MASTER_KEY",
    "APP_MASTER_KEY_FILE",
];

/// Everything the importer needs from its environment.
///
/// `HTTPS_PROXY` (the egress proxy, the importer's only way out) is read by the HTTP
/// client of the Claude reader, which arrives in wave 2.
#[derive(Debug)]
pub struct ImporterConfig {
    /// `BIND_ADDR`.
    pub bind_addr: SocketAddr,
    /// `INTERNAL_TOKEN` or `INTERNAL_TOKEN_FILE`: the api authenticates with it.
    pub internal_token: SecretString,
    /// `ANTHROPIC_API_KEY` or `ANTHROPIC_API_KEY_FILE`. Unset or an empty file means AI
    /// file reading is disabled (ADR-0021).
    pub anthropic_api_key: Option<SecretString>,
}

impl ImporterConfig {
    /// Reads and validates the configuration.
    pub fn from_env(env: &impl EnvSource) -> Result<Self, ConfigError> {
        config::forbid(env, &FORBIDDEN_VARIABLES)?;
        Ok(Self {
            bind_addr: pfl_platform::bind_addr(env, DEFAULT_PORT)?,
            internal_token: config::internal_token(env)?,
            anthropic_api_key: config::secret(env, "ANTHROPIC_API_KEY")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::Write as _;

    use secrecy::ExposeSecret as _;

    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";

    fn base_env() -> HashMap<&'static str, String> {
        HashMap::from([("INTERNAL_TOKEN", TOKEN.to_owned())])
    }

    #[test]
    fn contract_defaults_apply_and_ai_reading_is_off_without_a_key() {
        let config = ImporterConfig::from_env(&base_env()).unwrap();
        assert_eq!(config.bind_addr.to_string(), "0.0.0.0:8090");
        assert!(config.anthropic_api_key.is_none());
    }

    #[test]
    fn an_empty_key_file_means_disabled() {
        let empty = tempfile::NamedTempFile::new().unwrap();
        let mut env = base_env();
        env.insert("ANTHROPIC_API_KEY_FILE", empty.path().display().to_string());
        assert!(
            ImporterConfig::from_env(&env)
                .unwrap()
                .anthropic_api_key
                .is_none()
        );

        let mut key = tempfile::NamedTempFile::new().unwrap();
        writeln!(key, "test-key-not-real").unwrap();
        env.insert("ANTHROPIC_API_KEY_FILE", key.path().display().to_string());
        let config = ImporterConfig::from_env(&env).unwrap();
        assert_eq!(
            config.anthropic_api_key.unwrap().expose_secret(),
            "test-key-not-real"
        );
    }

    #[test]
    fn database_credentials_and_keys_are_refused() {
        for name in FORBIDDEN_VARIABLES {
            let mut env = base_env();
            env.insert(name, String::new());
            let error = ImporterConfig::from_env(&env).unwrap_err();
            assert!(error.to_string().contains(name), "{name} was accepted");
        }
    }

    #[test]
    fn the_internal_token_is_required_and_must_be_strong() {
        let missing: HashMap<&str, String> = HashMap::new();
        assert!(matches!(
            ImporterConfig::from_env(&missing),
            Err(ConfigError::Missing(_))
        ));
        let weak = HashMap::from([("INTERNAL_TOKEN", "short".to_owned())]);
        assert!(ImporterConfig::from_env(&weak).is_err());
    }

    #[test]
    fn debug_output_hides_every_secret() {
        let mut env = base_env();
        env.insert("ANTHROPIC_API_KEY", "test-key-not-real".to_owned());
        let rendered = format!("{:?}", ImporterConfig::from_env(&env).unwrap());
        assert!(!rendered.contains(TOKEN));
        assert!(!rendered.contains("test-key-not-real"));
    }
}
