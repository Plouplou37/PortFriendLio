//! Transactional email through the outbox (topic [`TOPIC`]).
//!
//! The api never talks to a mail server. It enqueues an [`EmailJob`] in the same
//! transaction as the change that calls for it (a magic link, an approved join request),
//! and the worker renders and sends it. The payload is the contract between the two:
//!
//! ```json
//! { "template": "magic_link", "to": "camille@example.test", "locale": "fr",
//!   "params": { "link": "https://…", "expires_in_minutes": 15, "circle_name": null } }
//! ```
//!
//! An email job necessarily carries personal data (the address) and often a one-time
//! link. Both are listed in the job's `scrub_keys`, so the worker deletes them from the
//! payload as soon as the job is done or dead-lettered ([`SCRUB_KEYS`]).

use serde::{Deserialize, Serialize};
use sqlx::PgExecutor;
use uuid::Uuid;

use super::{NewJob, enqueue as enqueue_job};
use crate::Locale;

/// The outbox topic of every email.
pub const TOPIC: &str = "email.send";

/// Payload keys erased once the job is finished: the recipient and the link.
pub const SCRUB_KEYS: &[&str] = &["to", "params"];

/// One email to send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailJob {
    /// Recipient address.
    pub to: String,
    /// Language of the email.
    pub locale: Locale,
    /// Which template, with its parameters (`template` and `params` in the payload).
    #[serde(flatten)]
    pub message: EmailMessage,
}

/// The templates and their parameters. Links are absolute URLs built by the api from
/// `PUBLIC_ORIGIN`; tokens travel in their query string, which Caddy never logs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "template", content = "params", rename_all = "snake_case")]
pub enum EmailMessage {
    /// A one-time sign-in link: the first factor, a TOTP or recovery code follows. When
    /// `circle_name` is set, the link verifies the email of a request to join that circle.
    MagicLink {
        /// The link, token included.
        link: String,
        /// How long the link stays valid.
        expires_in_minutes: u32,
        /// The circle asked to join, for a join request's verification.
        circle_name: Option<String>,
    },
    /// A one-time link to register the first passkey or authenticator app of an account.
    Enrollment {
        /// The link, token included.
        link: String,
        /// How long the link stays valid.
        expires_in_hours: u32,
    },
    /// To each admin of a circle: someone verified their email and asks to join.
    JoinRequestReceived {
        /// The circle.
        circle_name: String,
        /// Who asks, as they typed it.
        requester_display_name: String,
        /// The page where an admin approves or rejects the request.
        link: String,
    },
    /// To the requester: an admin approved the request.
    JoinRequestApproved {
        /// The circle.
        circle_name: String,
        /// The circle's page.
        link: String,
    },
}

impl EmailMessage {
    /// The template name, as in the payload's `template` field.
    pub const fn template(&self) -> &'static str {
        match self {
            Self::MagicLink { .. } => "magic_link",
            Self::Enrollment { .. } => "enrollment",
            Self::JoinRequestReceived { .. } => "join_request_received",
            Self::JoinRequestApproved { .. } => "join_request_approved",
        }
    }
}

/// Enqueues `email` in the caller's transaction. `idempotency_key` comes from the
/// business event (e.g. `email.magic_link:<token id>`), so a retried request never sends
/// the same email twice. Returns `None` for a duplicate.
pub async fn enqueue<'e>(
    executor: impl PgExecutor<'e>,
    idempotency_key: &str,
    email: &EmailJob,
    trace_context: Option<serde_json::Value>,
) -> Result<Option<Uuid>, sqlx::Error> {
    let payload =
        serde_json::to_value(email).map_err(|error| sqlx::Error::Encode(Box::new(error)))?;
    enqueue_job(
        executor,
        &NewJob {
            topic: TOPIC,
            idempotency_key,
            payload,
            trace_context,
            scrub_keys: SCRUB_KEYS,
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_payload_has_the_documented_shape() {
        let job = EmailJob {
            to: "camille@example.test".to_owned(),
            locale: Locale::Fr,
            message: EmailMessage::MagicLink {
                link: "https://localhost:8443/fr/auth/magic?token=abc".to_owned(),
                expires_in_minutes: 15,
                circle_name: None,
            },
        };
        assert_eq!(
            serde_json::to_value(&job).unwrap(),
            serde_json::json!({
                "to": "camille@example.test",
                "locale": "fr",
                "template": "magic_link",
                "params": {
                    "link": "https://localhost:8443/fr/auth/magic?token=abc",
                    "expires_in_minutes": 15,
                    "circle_name": null
                }
            })
        );
    }

    #[test]
    fn every_template_round_trips() {
        let messages = [
            EmailMessage::MagicLink {
                link: "l".to_owned(),
                expires_in_minutes: 15,
                circle_name: Some("Lunch club".to_owned()),
            },
            EmailMessage::Enrollment {
                link: "l".to_owned(),
                expires_in_hours: 24,
            },
            EmailMessage::JoinRequestReceived {
                circle_name: "Lunch club".to_owned(),
                requester_display_name: "Hugo".to_owned(),
                link: "l".to_owned(),
            },
            EmailMessage::JoinRequestApproved {
                circle_name: "Lunch club".to_owned(),
                link: "l".to_owned(),
            },
        ];
        let names: Vec<_> = messages.iter().map(EmailMessage::template).collect();
        assert_eq!(
            names,
            [
                "magic_link",
                "enrollment",
                "join_request_received",
                "join_request_approved"
            ]
        );
        for message in messages {
            let job = EmailJob {
                to: "hugo@example.test".to_owned(),
                locale: Locale::En,
                message,
            };
            let value = serde_json::to_value(&job).unwrap();
            assert_eq!(value["template"], job.message.template());
            assert_eq!(serde_json::from_value::<EmailJob>(value).unwrap(), job);
        }
    }

    #[test]
    fn an_unknown_template_is_refused() {
        let payload = serde_json::json!({
            "to": "a@example.test", "locale": "fr", "template": "newsletter", "params": {}
        });
        assert!(serde_json::from_value::<EmailJob>(payload).is_err());
    }
}
