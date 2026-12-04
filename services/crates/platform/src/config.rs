//! 12-factor configuration: everything comes from environment variables.
//!
//! Secrets follow the `_FILE` convention used by Docker secrets: when `X_FILE` is set,
//! the value of `X` is read from that file, trailing whitespace and newlines removed. An
//! empty file counts as unset, which is how an optional feature is switched off. Setting
//! both `X` and `X_FILE` is refused as ambiguous. Secrets are returned as
//! [`SecretString`], which is wiped on drop and prints as `[REDACTED]`.
//!
//! Every function reads through an [`EnvSource`], so tests pass a map instead of
//! mutating the process environment (which is `unsafe` in Rust 2024).

use std::collections::HashMap;
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use secrecy::{ExposeSecret as _, SecretString};

/// Where configuration values come from.
pub trait EnvSource {
    /// The raw value of `name`, if set.
    fn var(&self, name: &str) -> Option<String>;
}

/// The real process environment.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessEnv;

impl EnvSource for ProcessEnv {
    fn var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
}

impl<K, V, S> EnvSource for HashMap<K, V, S>
where
    K: std::borrow::Borrow<str> + std::hash::Hash + Eq,
    V: AsRef<str>,
    S: std::hash::BuildHasher,
{
    fn var(&self, name: &str) -> Option<String> {
        self.get(name).map(|value| value.as_ref().to_owned())
    }
}

/// A configuration problem. Messages name the variable, never its value.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// A required variable is unset or empty.
    #[error("{0} is required but not set")]
    Missing(String),
    /// A variable is set but unusable.
    #[error("{name} is invalid: {reason}")]
    Invalid {
        /// Variable name.
        name: String,
        /// What is wrong, without echoing the value.
        reason: String,
    },
    /// Both `X` and `X_FILE` are set.
    #[error("both {0} and {0}_FILE are set; set only one")]
    Ambiguous(String),
    /// `X_FILE` points to a file that cannot be read.
    #[error("{name}_FILE could not be read")]
    SecretFile {
        /// Variable name (without the `_FILE` suffix).
        name: String,
        /// The I/O error.
        #[source]
        source: std::io::Error,
    },
}

impl ConfigError {
    /// Shorthand for [`ConfigError::Invalid`].
    pub fn invalid(name: &str, reason: impl Display) -> Self {
        Self::Invalid {
            name: name.to_owned(),
            reason: reason.to_string(),
        }
    }
}

/// The value of `name`, treating an empty string as unset.
pub fn optional(env: &impl EnvSource, name: &str) -> Option<String> {
    env.var(name).filter(|value| !value.is_empty())
}

/// The value of `name`, which must be set and non-empty.
pub fn required(env: &impl EnvSource, name: &str) -> Result<String, ConfigError> {
    optional(env, name).ok_or_else(|| ConfigError::Missing(name.to_owned()))
}

/// Parses `name`, falling back to `default` when unset.
pub fn parse_or<T>(env: &impl EnvSource, name: &str, default: T) -> Result<T, ConfigError>
where
    T: FromStr,
    T::Err: Display,
{
    optional(env, name).map_or(Ok(default), |raw| {
        raw.parse()
            .map_err(|error| ConfigError::invalid(name, error))
    })
}

/// A path given by `name`, if set.
pub fn path(env: &impl EnvSource, name: &str) -> Option<PathBuf> {
    optional(env, name).map(PathBuf::from)
}

/// A secret read with the `_FILE` convention.
///
/// `None` when neither variable is set, or when `X_FILE` names an empty file: that is how
/// an optional feature is switched off (e.g. an empty `ANTHROPIC_API_KEY_FILE`).
pub fn secret(env: &impl EnvSource, name: &str) -> Result<Option<SecretString>, ConfigError> {
    let file_var = format!("{name}_FILE");
    match (optional(env, name), path(env, &file_var)) {
        (Some(_), Some(_)) => Err(ConfigError::Ambiguous(name.to_owned())),
        (Some(value), None) => Ok(Some(SecretString::from(value))),
        (None, Some(file)) => read_secret_file(name, &file),
        (None, None) => Ok(None),
    }
}

/// A secret read with the `_FILE` convention, which must be set and non-empty.
pub fn required_secret(env: &impl EnvSource, name: &str) -> Result<SecretString, ConfigError> {
    secret(env, name)?
        .ok_or_else(|| ConfigError::Missing(format!("{name} (or a non-empty {name}_FILE)")))
}

fn read_secret_file(name: &str, file: &Path) -> Result<Option<SecretString>, ConfigError> {
    let mut contents = std::fs::read_to_string(file).map_err(|source| ConfigError::SecretFile {
        name: name.to_owned(),
        source,
    })?;
    // Editors and `echo` add a final newline; Windows editors add `\r\n`.
    let trimmed_len = contents.trim_end().len();
    contents.truncate(trimmed_len);
    Ok((!contents.is_empty()).then(|| SecretString::from(contents)))
}

/// Shortest accepted `INTERNAL_TOKEN`, the bearer secret between `api` and `importer`.
pub const MIN_INTERNAL_TOKEN_LEN: usize = 32;

/// Reads `INTERNAL_TOKEN` (or `INTERNAL_TOKEN_FILE`) and refuses weak values.
pub fn internal_token(env: &impl EnvSource) -> Result<SecretString, ConfigError> {
    let token = required_secret(env, "INTERNAL_TOKEN")?;
    if token.expose_secret().chars().count() < MIN_INTERNAL_TOKEN_LEN {
        return Err(ConfigError::invalid(
            "INTERNAL_TOKEN",
            format_args!(
                "must be at least {MIN_INTERNAL_TOKEN_LEN} characters (e.g. `openssl rand -hex 32`)"
            ),
        ));
    }
    Ok(token)
}

/// Refuses to start when variables that must never reach this service are present.
///
/// The importer uses it to make sure it never receives database credentials or the
/// master key, even through a copy-paste mistake in the Compose file (ADR-0012).
pub fn forbid(env: &impl EnvSource, names: &[&str]) -> Result<(), ConfigError> {
    match names.iter().find(|name| env.var(name).is_some()) {
        Some(name) => Err(ConfigError::invalid(
            name,
            "must not be set for this service (see ADR-0012)",
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn secret_file(contents: &str) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(contents.as_bytes()).unwrap();
        file
    }

    #[test]
    fn empty_values_count_as_unset() {
        let env = env(&[("OTEL_EXPORTER_OTLP_ENDPOINT", "")]);
        assert_eq!(optional(&env, "OTEL_EXPORTER_OTLP_ENDPOINT"), None);
        assert!(matches!(
            required(&env, "OTEL_EXPORTER_OTLP_ENDPOINT"),
            Err(ConfigError::Missing(_))
        ));
    }

    #[test]
    fn parse_or_uses_default_and_reports_bad_values() {
        let env = env(&[("BIND_ADDR", "not an address")]);
        let default: std::net::SocketAddr = "0.0.0.0:8080".parse().unwrap();
        assert_eq!(parse_or(&env, "UNSET", default).unwrap(), default);
        let error = parse_or(&env, "BIND_ADDR", default).unwrap_err();
        assert!(error.to_string().starts_with("BIND_ADDR is invalid"));
        assert!(!error.to_string().contains("not an address"));
    }

    #[test]
    fn secret_is_read_from_file_with_trailing_newline_trimmed() {
        for contents in ["s3cret-value\n", "s3cret-value\r\n", "s3cret-value"] {
            let file = secret_file(contents);
            let env = env(&[("INTERNAL_TOKEN_FILE", file.path().to_str().unwrap())]);
            let value = required_secret(&env, "INTERNAL_TOKEN").unwrap();
            assert_eq!(value.expose_secret(), "s3cret-value");
        }
    }

    #[test]
    fn secret_file_keeps_inner_and_leading_whitespace_but_trims_the_end() {
        let file = secret_file(" a b \t \r\n\n");
        let env = env(&[("TOKEN_FILE", file.path().to_str().unwrap())]);
        assert_eq!(
            required_secret(&env, "TOKEN").unwrap().expose_secret(),
            " a b"
        );
    }

    #[test]
    fn an_empty_secret_file_switches_an_optional_feature_off() {
        for contents in ["", "\n", " \r\n"] {
            let file = secret_file(contents);
            let env = env(&[("ANTHROPIC_API_KEY_FILE", file.path().to_str().unwrap())]);
            assert!(secret(&env, "ANTHROPIC_API_KEY").unwrap().is_none());
            let error = required_secret(&env, "ANTHROPIC_API_KEY").unwrap_err();
            assert!(matches!(error, ConfigError::Missing(_)));
            assert!(error.to_string().contains("ANTHROPIC_API_KEY_FILE"));
        }
    }

    #[test]
    fn secret_may_come_from_the_plain_variable() {
        let env = env(&[("DATABASE_URL", "postgres://example")]);
        assert_eq!(
            required_secret(&env, "DATABASE_URL")
                .unwrap()
                .expose_secret(),
            "postgres://example"
        );
    }

    #[test]
    fn secret_set_twice_is_ambiguous() {
        let file = secret_file("one");
        let env = env(&[
            ("DATABASE_URL", "two"),
            ("DATABASE_URL_FILE", file.path().to_str().unwrap()),
        ]);
        assert!(matches!(
            secret(&env, "DATABASE_URL"),
            Err(ConfigError::Ambiguous(_))
        ));
    }

    #[test]
    fn secret_file_errors_are_reported_without_the_value() {
        let env_missing = env(&[("TOKEN_FILE", "/definitely/not/here")]);
        assert!(matches!(
            secret(&env_missing, "TOKEN"),
            Err(ConfigError::SecretFile { .. })
        ));
        assert!(matches!(
            required_secret(&env(&[]), "TOKEN"),
            Err(ConfigError::Missing(_))
        ));
    }

    #[test]
    fn secrets_are_redacted_in_debug_output() {
        let env = env(&[("TOKEN", "do-not-print-me")]);
        let value = required_secret(&env, "TOKEN").unwrap();
        assert!(!format!("{value:?}").contains("do-not-print-me"));
    }

    #[test]
    fn internal_token_must_be_long_enough() {
        let short = env(&[("INTERNAL_TOKEN", "too-short")]);
        assert!(internal_token(&short).is_err());
        let long = "a".repeat(MIN_INTERNAL_TOKEN_LEN);
        let ok = env(&[("INTERNAL_TOKEN", long.as_str())]);
        assert_eq!(internal_token(&ok).unwrap().expose_secret(), long);
    }

    #[test]
    fn forbid_rejects_present_variables_even_when_empty() {
        let env = env(&[("DATABASE_URL", "")]);
        assert!(forbid(&env, &["APP_MASTER_KEY_FILE"]).is_ok());
        assert!(forbid(&env, &["APP_MASTER_KEY_FILE", "DATABASE_URL"]).is_err());
    }
}
