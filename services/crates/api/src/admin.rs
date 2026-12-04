//! `api admin create-founder`: the one account that does not come from an invitation
//! (ADR-0023).
//!
//! It is meant for an empty installation. It creates the account and prints a one-time
//! enrollment link (24 hours, single use). Run again before the founder has enrolled, it
//! issues a fresh link and invalidates the previous one. Once the founder has a passkey
//! or an authenticator app, or as soon as any other account exists, it refuses: it can
//! never become a back door for creating accounts.
//!
//! It runs as `pfl_api`, under the same row-level security as any request.

use pfl_crypto::MasterKey;
use pfl_db::rls::act_as;
use pfl_db::{Locale, UserId};
use sqlx::PgPool;
use uuid::Uuid;

use crate::accounts::{self, AccountError, NewAccount};
use crate::enrollment::{self, EnrollmentLink};
use crate::origin::PublicOrigin;

/// Why the founder could not be created.
#[derive(Debug, thiserror::Error)]
pub enum FounderError {
    /// The email is not a plausible address.
    #[error("the email address is not valid")]
    InvalidEmail,
    /// The display name is empty, too long or has control characters.
    #[error("the display name must have 1 to 60 characters")]
    InvalidDisplayName,
    /// Other accounts exist: new accounts come from circle invitations.
    #[error("this installation already has accounts; new people join through circle invitations")]
    NotEmpty,
    /// The founder already registered a passkey or an authenticator app.
    #[error("the founder has already enrolled; sign in instead")]
    AlreadyEnrolled,
    /// The account could not be created.
    #[error(transparent)]
    Account(#[from] AccountError),
}

impl From<sqlx::Error> for FounderError {
    fn from(error: sqlx::Error) -> Self {
        Self::Account(AccountError::Database(error))
    }
}

/// What `create-founder` did.
#[derive(Debug, Clone)]
pub struct Founder {
    /// The founder's account.
    pub user_id: UserId,
    /// `false` for a new account, `true` when a fresh link replaced an unused one.
    pub reissued: bool,
    /// The enrollment link to open.
    pub link: EnrollmentLink,
}

/// Creates the founder's account (or re-issues its link), as described in the module docs.
pub async fn create_founder(
    db: &PgPool,
    master_key: &MasterKey,
    origin: &PublicOrigin,
    email: &str,
    display_name: &str,
    locale: Locale,
) -> Result<Founder, FounderError> {
    let email = accounts::normalize_email(email).ok_or(FounderError::InvalidEmail)?;
    let display_name =
        accounts::normalize_display_name(display_name).ok_or(FounderError::InvalidDisplayName)?;

    let mut tx = db.begin().await?;
    // Two concurrent runs would both see an empty installation.
    sqlx::query!("SELECT pg_advisory_xact_lock(hashtext('pfl.admin.create_founder'))")
        .fetch_one(&mut *tx)
        .await?;
    let existing = sqlx::query_scalar!("SELECT auth_find_user_by_email($1)", email)
        .fetch_one(&mut *tx)
        .await?;
    let accounts = sqlx::query_scalar!("SELECT admin_account_count()")
        .fetch_one(&mut *tx)
        .await?
        .unwrap_or_default();

    let founder = match (existing, accounts) {
        (None, 0) => {
            let user_id = UserId::new(Uuid::new_v4());
            act_as(&mut tx, user_id).await?;
            let account = NewAccount {
                id: user_id,
                email: &email,
                display_name: &display_name,
                locale,
            };
            accounts::create(&mut tx, master_key, &account).await?;
            let link = enrollment::issue(&mut tx, user_id, locale, origin).await?;
            Founder {
                user_id,
                reissued: false,
                link,
            }
        }
        (Some(id), 1) => {
            let user_id = UserId::new(id);
            act_as(&mut tx, user_id).await?;
            if has_enrolled(&mut tx, user_id).await? {
                return Err(FounderError::AlreadyEnrolled);
            }
            let link = enrollment::issue(&mut tx, user_id, locale, origin).await?;
            Founder {
                user_id,
                reissued: true,
                link,
            }
        }
        _ => return Err(FounderError::NotEmpty),
    };
    tx.commit().await?;
    Ok(founder)
}

/// True once the account has a passkey or a confirmed authenticator app.
async fn has_enrolled(conn: &mut sqlx::PgConnection, user: UserId) -> Result<bool, sqlx::Error> {
    let enrolled = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM webauthn_credentials WHERE user_id = $1)
               OR EXISTS (SELECT 1 FROM totp_secrets WHERE user_id = $1 AND confirmed_at IS NOT NULL)
               AS "enrolled!""#,
        user.as_uuid(),
    )
    .fetch_one(conn)
    .await?;
    Ok(enrolled)
}

/// The founder's instructions, as printed by `api admin create-founder`.
pub fn instructions(founder: &Founder, email: &str) -> String {
    let what = if founder.reissued {
        "A new enrollment link was issued (the previous one no longer works)"
    } else {
        "The founder account was created"
    };
    // Whole seconds, UTC: e.g. 2026-12-05T22:11:24Z.
    let expires = founder
        .link
        .expires_at
        .replace_nanosecond(0)
        .ok()
        .and_then(|at| {
            at.format(&time::format_description::well_known::Rfc3339)
                .ok()
        })
        .unwrap_or_else(|| "24 hours from now".to_owned());
    format!(
        "{what} for {email}.\n\
         Open this one-time link on the device you will sign in with, before {expires}:\n\n  \
         {url}\n\n\
         It works once. Treat it like a password: anyone who opens it first becomes the founder.\n",
        email = email.trim(),
        url = founder.link.url,
    )
}
