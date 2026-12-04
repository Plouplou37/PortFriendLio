//! Creating accounts. Every account gets its own data key at birth (ADR-0007), so
//! anything sealed for it later (its TOTP secret, its amounts) has a key to use.
//!
//! Accounts come from two places only (ADR-0023): `api admin create-founder`, and a
//! verified join request. Both call [`create`].

use pfl_crypto::{DataKey, KeyVersion, MasterKey};
use pfl_db::{Locale, UserId};
use sqlx::PgConnection;

/// Longest email address (RFC 5321 path limit), as in the `users` table.
pub const MAX_EMAIL_LEN: usize = 254;
/// Longest display name, in characters, as in the `users` table.
pub const MAX_DISPLAY_NAME_CHARS: usize = 60;

/// Why an account could not be created.
#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    /// The data key could not be wrapped (never expected).
    #[error("could not wrap the new account's data key")]
    Crypto(#[source] pfl_crypto::CryptoError),
    /// The database refused (e.g. the email is taken). The message names a constraint,
    /// never a value.
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

/// A new account's details, already validated ([`normalize_email`], [`normalize_display_name`]).
#[derive(Debug, Clone)]
pub struct NewAccount<'a> {
    /// Its id, chosen by the caller (the transaction already acts for it).
    pub id: UserId,
    /// Email address.
    pub email: &'a str,
    /// Display name.
    pub display_name: &'a str,
    /// Preferred language.
    pub locale: Locale,
}

/// Inserts the account and its wrapped data key. Must run in a transaction acting for
/// `account.id` (`pfl_db::rls::act_as`): the RLS policies only let a transaction create
/// the account it acts for.
pub async fn create(
    conn: &mut PgConnection,
    master_key: &MasterKey,
    account: &NewAccount<'_>,
) -> Result<(), AccountError> {
    let dek = DataKey::generate(KeyVersion::INITIAL);
    let wrapped = master_key
        .wrap(&dek, account.id.as_uuid())
        .map_err(AccountError::Crypto)?;
    sqlx::query!(
        "INSERT INTO users (id, email, display_name, locale) VALUES ($1, $2, $3, $4)",
        account.id.as_uuid(),
        account.email,
        account.display_name,
        account.locale.as_str(),
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO user_keys (user_id, key_version, master_key_version, wrapped_dek)
         VALUES ($1, $2, $3, $4)",
        account.id.as_uuid(),
        i16::from(dek.version().get()),
        i16::from(master_key.version().get()),
        wrapped.as_bytes(),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Trims an email address and checks its shape: one `@` with something on each side, no
/// whitespace or control characters, at most [`MAX_EMAIL_LEN`] bytes. Whether it
/// receives mail is proven by a magic link, not here.
pub fn normalize_email(raw: &str) -> Option<String> {
    let email = raw.trim();
    let (local, domain) = email.split_once('@')?;
    let well_formed = (3..=MAX_EMAIL_LEN).contains(&email.len())
        && !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && !email.chars().any(|c| c.is_whitespace() || c.is_control());
    well_formed.then(|| email.to_owned())
}

/// Trims a display name and checks it has 1 to [`MAX_DISPLAY_NAME_CHARS`] characters and
/// no control characters.
pub fn normalize_display_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let well_formed = (1..=MAX_DISPLAY_NAME_CHARS).contains(&name.chars().count())
        && !name.chars().any(char::is_control);
    well_formed.then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails_are_trimmed_and_shape_checked() {
        assert_eq!(
            normalize_email("  camille@example.test \n").as_deref(),
            Some("camille@example.test")
        );
        for bad in [
            "",
            "camille",
            "@example.test",
            "camille@",
            "a@b@c",
            "cam ille@example.test",
            "c\u{0}@x.y",
        ] {
            assert_eq!(normalize_email(bad), None, "{bad:?}");
        }
        let long = format!("{}@example.test", "a".repeat(250));
        assert_eq!(normalize_email(&long), None);
    }

    #[test]
    fn display_names_are_trimmed_and_bounded() {
        assert_eq!(
            normalize_display_name("  Camille ").as_deref(),
            Some("Camille")
        );
        assert_eq!(
            normalize_display_name(&"é".repeat(60)).map(|n| n.chars().count()),
            Some(60)
        );
        for bad in ["", "   ", &"é".repeat(61), "Cam\u{7}ille"] {
            assert_eq!(normalize_display_name(bad), None, "{bad:?}");
        }
    }
}
