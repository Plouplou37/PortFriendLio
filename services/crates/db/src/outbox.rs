//! Producer side of the transactional outbox ([ADR-0011]).
//!
//! Call [`enqueue`] with the *same transaction* as the business change, so the job exists
//! if and only if the change was committed. The `worker` service consumes the jobs.
//!
//! [ADR-0011]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0011-transactional-outbox-postgres-queue.md

pub mod email;

use sqlx::PgExecutor;
use uuid::Uuid;

/// A side effect to run after commit.
///
/// The payload must carry ids only, never amounts: it is stored in clear and handlers
/// fetch anything else through authorized code paths ([ADR-0017], [ADR-0018]). A job that
/// acts for one user carries `"user_id"`, and its handler runs under that user's
/// row-level security ([`crate::rls::with_user`]). The rare payload that must hold
/// personal data or a one-time link for a while (an email) lists those keys in
/// [`NewJob::scrub_keys`].
///
/// [ADR-0017]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0017-realtime-websocket-listen-notify.md
/// [ADR-0018]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0018-observability-opentelemetry.md
#[derive(Debug, Clone)]
pub struct NewJob<'a> {
    /// Dotted topic that selects the handler, e.g. `trade.published`.
    pub topic: &'a str,
    /// Derived from the business event (e.g. `trade.published:<entry id>`), so retrying
    /// a request never enqueues the same job twice.
    pub idempotency_key: &'a str,
    /// JSON object with the ids the handler needs.
    pub payload: serde_json::Value,
    /// W3C trace context of the current request, so the worker joins the same trace.
    pub trace_context: Option<serde_json::Value>,
    /// Top-level payload keys the worker deletes once the job is done or dead-lettered.
    pub scrub_keys: &'a [&'a str],
}

/// Enqueues `job`, or does nothing if a job with the same idempotency key exists.
///
/// Returns the new job's id, or `None` for a duplicate.
pub async fn enqueue<'e>(
    executor: impl PgExecutor<'e>,
    job: &NewJob<'_>,
) -> Result<Option<Uuid>, sqlx::Error> {
    let scrub_keys: Vec<String> = job.scrub_keys.iter().map(|&key| key.to_owned()).collect();
    sqlx::query_scalar!(
        r#"
        INSERT INTO outbox (topic, idempotency_key, payload, trace_context, scrub_keys)
        VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT (idempotency_key) DO NOTHING
        RETURNING id
        "#,
        job.topic,
        job.idempotency_key,
        job.payload,
        job.trace_context,
        &scrub_keys,
    )
    .fetch_optional(executor)
    .await
}
