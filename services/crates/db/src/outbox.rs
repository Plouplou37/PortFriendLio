//! Producer side of the transactional outbox ([ADR-0011]).
//!
//! Call [`enqueue`] with the *same transaction* as the business change, so the job exists
//! if and only if the change was committed. The `worker` service consumes the jobs.
//!
//! [ADR-0011]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0011-transactional-outbox-postgres-queue.md

use sqlx::PgExecutor;
use uuid::Uuid;

/// A side effect to run after commit.
///
/// The payload must carry ids only, never amounts or personal data: it is stored in clear
/// and handlers fetch anything else through authorized code paths ([ADR-0017], [ADR-0018]).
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
}

/// Enqueues `job`, or does nothing if a job with the same idempotency key exists.
///
/// Returns the new job's id, or `None` for a duplicate.
pub async fn enqueue<'e>(
    executor: impl PgExecutor<'e>,
    job: &NewJob<'_>,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO outbox (topic, idempotency_key, payload, trace_context)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (idempotency_key) DO NOTHING
        RETURNING id
        "#,
        job.topic,
        job.idempotency_key,
        job.payload,
        job.trace_context,
    )
    .fetch_optional(executor)
    .await
}
