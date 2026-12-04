//! The `email.send` handler ([`pfl_db::outbox::email`]).
//!
//! This module fixes the interface; delivery itself arrives with the sign-in flows. An
//! [`EmailSender`] renders an [`EmailJob`] in its locale and hands it to the mail server.
//! The SMTP sender will read its configuration from `SMTP_URL_FILE` (a secret:
//! `smtp://user:password@host:port`, or empty to disable email) and `MAIL_FROM`.
//!
//! Until a sender is registered, `email.send` jobs are retried with backoff and end up
//! dead-lettered, like any job without a handler.

use std::sync::Arc;

use pfl_db::outbox::email::{EmailJob, TOPIC};
use uuid::Uuid;

use crate::outbox::{BoxFuture, DuplicateTopic, HandlerRegistry, Job, JobError, JobHandler};

/// Renders and delivers one email.
pub trait EmailSender: Send + Sync + 'static {
    /// Sends `email`. `job_id` is the same on every retry of a job: derive the
    /// `Message-ID` from it, so a job that is delivered twice (at-least-once) reaches the
    /// recipient's mailbox as one message. Errors must not quote the address or the link.
    fn send<'a>(&'a self, job_id: Uuid, email: &'a EmailJob)
    -> BoxFuture<'a, Result<(), JobError>>;
}

/// Runs `email.send` jobs with an [`EmailSender`].
#[derive(Debug, Clone)]
pub struct EmailHandler<S> {
    sender: Arc<S>,
}

impl<S: EmailSender> EmailHandler<S> {
    /// Wraps `sender`.
    pub fn new(sender: S) -> Self {
        Self {
            sender: Arc::new(sender),
        }
    }
}

impl<S: EmailSender> JobHandler for EmailHandler<S> {
    fn handle<'a>(&'a self, job: &'a Job) -> BoxFuture<'a, Result<(), JobError>> {
        Box::pin(async move {
            // The payload holds an address and a link: never echo it in the error.
            let email: EmailJob = serde_json::from_value(job.payload.clone())
                .map_err(|_| JobError::new("malformed email.send payload"))?;
            self.sender.send(job.id, &email).await
        })
    }
}

/// Registers the `email.send` handler.
pub fn register(
    registry: &mut HandlerRegistry,
    sender: impl EmailSender,
) -> Result<(), DuplicateTopic> {
    registry.register(TOPIC, EmailHandler::new(sender))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use pfl_db::Locale;
    use pfl_db::outbox::email::EmailMessage;

    use super::*;

    #[derive(Default)]
    struct Outbox(Mutex<Vec<(Uuid, EmailJob)>>);

    impl EmailSender for Arc<Outbox> {
        fn send<'a>(
            &'a self,
            job_id: Uuid,
            email: &'a EmailJob,
        ) -> BoxFuture<'a, Result<(), JobError>> {
            Box::pin(async move {
                self.0.lock().unwrap().push((job_id, email.clone()));
                Ok(())
            })
        }
    }

    fn job(payload: serde_json::Value) -> Job {
        Job {
            id: Uuid::from_u128(7),
            topic: TOPIC.to_owned(),
            payload,
            idempotency_key: "email.enrollment:1".to_owned(),
            attempt: 1,
            trace_context: None,
        }
    }

    #[tokio::test]
    async fn a_job_reaches_the_sender_as_a_typed_email() {
        let sent = Arc::new(Outbox::default());
        let handler = EmailHandler::new(Arc::clone(&sent));
        let payload = serde_json::json!({
            "to": "camille@example.test",
            "locale": "en",
            "template": "enrollment",
            "params": { "link": "https://localhost:8443/en/auth/enroll?token=t", "expires_in_hours": 24 }
        });
        handler.handle(&job(payload)).await.unwrap();

        let sent = sent.0.lock().unwrap();
        assert_eq!(
            *sent,
            [(
                Uuid::from_u128(7),
                EmailJob {
                    to: "camille@example.test".to_owned(),
                    locale: Locale::En,
                    message: EmailMessage::Enrollment {
                        link: "https://localhost:8443/en/auth/enroll?token=t".to_owned(),
                        expires_in_hours: 24,
                    },
                }
            )]
        );
    }

    #[tokio::test]
    async fn a_malformed_payload_fails_without_quoting_it() {
        let handler = EmailHandler::new(Arc::new(Outbox::default()));
        let payload = serde_json::json!({ "to": "camille@example.test", "template": "nope" });
        let error = handler.handle(&job(payload)).await.unwrap_err();
        assert_eq!(error.to_string(), "malformed email.send payload");
    }

    #[test]
    fn the_handler_registers_under_its_topic() {
        let mut registry = HandlerRegistry::new();
        register(&mut registry, Arc::new(Outbox::default())).unwrap();
        assert_eq!(
            registry.topics().into_iter().collect::<Vec<_>>(),
            ["email.send"]
        );
        assert!(register(&mut registry, Arc::new(Outbox::default())).is_err());
    }
}
