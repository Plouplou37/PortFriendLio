//! Consumer side of the transactional outbox ([ADR-0011]).
//!
//! # Delivery model
//!
//! * **Claim with a lease.** One statement picks up to `batch_size` due jobs with
//!   `FOR UPDATE SKIP LOCKED` (concurrent consumers skip each other's rows), increments
//!   their attempt counter and pushes `available_at` to the end of a lease. If the worker
//!   dies mid-job, the lease expires and another consumer picks the job up again.
//! * **At least once.** A job can therefore run more than once, so every handler must be
//!   idempotent: check "already done?" (keyed by the job id or idempotency key) before
//!   acting.
//! * **Fenced completion.** Results are written only if the row still carries the attempt
//!   number we claimed. A slow consumer whose lease expired cannot overwrite the outcome
//!   of the consumer that took over.
//! * **Retries and dead letters.** A failure reschedules the job after an exponential
//!   backoff. When the attempts are exhausted the job is dead-lettered for an operator,
//!   instead of blocking the queue or retrying forever.
//! * **Bounded handlers.** The jobs of a batch run concurrently, each in its own task with
//!   a timeout of half the lease, so a job always reports back before its lease ends. A
//!   panic or a hang fails that one job and nothing else.
//! * **No ordering.** Jobs are claimed oldest first, but run concurrently and may be
//!   retried, so handlers must not assume any order between jobs.
//! * **Scrubbing.** When a job is done or dead-lettered, the payload keys its producer
//!   listed in `scrub_keys` (an email's address and link) are deleted from it.
//! * **Acting for a user.** The worker connects as `pfl_worker`, under row-level
//!   security. A job that acts for one user carries `"user_id"` in its payload
//!   ([`Job::acting_user`]) and its handler runs every query through
//!   `pfl_db::rls::with_user`, exactly like the api.
//!
//! The database clock (`now()`) is the only clock involved, so consumers on different
//! machines never disagree about what is due.
//!
//! [ADR-0011]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0011-transactional-outbox-postgres-queue.md

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;
use tracing::Instrument as _;
use uuid::Uuid;

/// Longest error message stored in `outbox.last_error` (the column allows 2,000 chars).
const MAX_ERROR_LEN: usize = 1000;

/// A claimed job.
#[derive(Debug, Clone)]
pub struct Job {
    /// Job id; a natural idempotency key for handlers.
    pub id: Uuid,
    /// Dotted topic that selected the handler, e.g. `trade.published`.
    pub topic: String,
    /// Ids the handler needs. Never amounts or personal data.
    pub payload: serde_json::Value,
    /// The producer's idempotency key.
    pub idempotency_key: String,
    /// 1 on the first run, 2 on the first retry, and so on.
    pub attempt: i32,
    /// W3C trace context of the request that created the job.
    pub trace_context: Option<serde_json::Value>,
}

impl Job {
    /// The user this job acts for: the payload's `"user_id"`, if any. Handlers that touch
    /// user data run their queries under it (`pfl_db::rls::with_user`); a payload whose
    /// `user_id` is not a UUID fails the job.
    pub fn acting_user(&self) -> Result<Option<pfl_db::UserId>, JobError> {
        match self.payload.get("user_id") {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(serde_json::Value::String(raw)) => raw
                .parse::<Uuid>()
                .map(|id| Some(pfl_db::UserId::new(id)))
                .map_err(|_| JobError::new("payload user_id is not a UUID")),
            Some(_) => Err(JobError::new("payload user_id is not a string")),
        }
    }
}

/// A handler failure. The message is stored in `outbox.last_error`, so it must not contain
/// amounts or personal data (ADR-0018).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct JobError(String);

impl JobError {
    /// Creates an error with a short, data-free explanation.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }

    fn for_storage(&self) -> String {
        match self.0.char_indices().nth(MAX_ERROR_LEN) {
            Some((cut, _)) => self.0[..cut].to_owned(),
            None => self.0.clone(),
        }
    }
}

/// A boxed, sendable future, as returned by [`JobHandler::handle`].
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Runs the jobs of one topic.
///
/// Implementations must be idempotent: the same job may be delivered more than once.
pub trait JobHandler: Send + Sync + 'static {
    /// Performs the job.
    fn handle<'a>(&'a self, job: &'a Job) -> BoxFuture<'a, Result<(), JobError>>;
}

/// Raised when two handlers claim the same topic.
#[derive(Debug, thiserror::Error)]
#[error("a handler is already registered for topic {0}")]
pub struct DuplicateTopic(pub &'static str);

/// Maps each topic to its handler.
#[derive(Clone, Default)]
pub struct HandlerRegistry {
    handlers: HashMap<&'static str, Arc<dyn JobHandler>>,
}

impl HandlerRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `handler` for `topic`.
    pub fn register(
        &mut self,
        topic: &'static str,
        handler: impl JobHandler,
    ) -> Result<(), DuplicateTopic> {
        if self.handlers.contains_key(topic) {
            return Err(DuplicateTopic(topic));
        }
        self.handlers.insert(topic, Arc::new(handler));
        Ok(())
    }

    /// Registered topics, sorted.
    pub fn topics(&self) -> BTreeSet<&'static str> {
        self.handlers.keys().copied().collect()
    }

    fn get(&self, topic: &str) -> Option<Arc<dyn JobHandler>> {
        self.handlers.get(topic).cloned()
    }
}

impl fmt::Debug for HandlerRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HandlerRegistry")
            .field("topics", &self.topics())
            .finish()
    }
}

/// Exponential backoff: `base`, `2·base`, `4·base`… capped at `max`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backoff {
    /// Delay after the first failure.
    pub base: Duration,
    /// Longest delay between two attempts.
    pub max: Duration,
}

impl Backoff {
    /// Delay before retrying a job whose attempt number `attempt` just failed.
    pub fn delay(&self, attempt: u32) -> Duration {
        let factor = 1_u32
            .checked_shl(attempt.saturating_sub(1))
            .unwrap_or(u32::MAX);
        self.base.saturating_mul(factor).min(self.max)
    }
}

/// Consumer tuning.
#[derive(Debug, Clone, Copy)]
pub struct OutboxSettings {
    /// Jobs claimed per round trip.
    pub batch_size: u16,
    /// Attempts before a job is dead-lettered.
    pub max_attempts: u16,
    /// Delay between attempts.
    pub backoff: Backoff,
    /// How long a claimed job stays invisible to other consumers.
    pub lease: Duration,
    /// Pause between polls when the queue is empty.
    pub poll_interval: Duration,
    /// On shutdown, how long jobs in flight may take to finish. Past it they are
    /// abandoned: their lease expires and another consumer retries them.
    pub shutdown_grace: Duration,
}

impl Default for OutboxSettings {
    fn default() -> Self {
        Self {
            batch_size: 10,
            max_attempts: 8,
            backoff: Backoff {
                base: Duration::from_secs(1),
                max: Duration::from_mins(15),
            },
            lease: Duration::from_mins(5),
            poll_interval: Duration::from_secs(1),
            // Compose gives the worker 20 s between SIGTERM and SIGKILL.
            shutdown_grace: Duration::from_secs(10),
        }
    }
}

/// Settings that cannot work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidSettings {
    /// `batch_size` is zero: nothing would ever be claimed.
    #[error("batch_size must be at least 1")]
    EmptyBatch,
    /// `max_attempts` is zero: every job would be dead-lettered unseen.
    #[error("max_attempts must be at least 1")]
    NoAttempts,
    /// The lease is too short to leave the handler any time.
    #[error("lease must be at least 2 ms")]
    LeaseTooShort,
}

impl OutboxSettings {
    /// Checks that the settings can work.
    pub fn validate(&self) -> Result<(), InvalidSettings> {
        if self.batch_size == 0 {
            Err(InvalidSettings::EmptyBatch)
        } else if self.max_attempts == 0 {
            Err(InvalidSettings::NoAttempts)
        } else if self.lease < Duration::from_millis(2) {
            Err(InvalidSettings::LeaseTooShort)
        } else {
            Ok(())
        }
    }

    /// A handler gets half the lease, so it always finishes (or is abandoned) before
    /// another consumer may claim the same job.
    fn handler_timeout(&self) -> Duration {
        self.lease / 2
    }
}

/// What happened to a processed job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The handler succeeded; the job is done.
    Done,
    /// The handler failed; the job will be retried.
    Retried,
    /// The handler failed on its last attempt; the job is dead-lettered.
    DeadLettered,
    /// The lease had expired and another consumer owns the job; our result was dropped.
    LeaseLost,
}

/// Polls the outbox and runs due jobs. Cheap to clone: clones share the pool and handlers.
#[derive(Debug, Clone)]
pub struct Consumer {
    db: PgPool,
    registry: Arc<HandlerRegistry>,
    settings: OutboxSettings,
}

impl Consumer {
    /// Creates a consumer.
    pub fn new(
        db: PgPool,
        registry: HandlerRegistry,
        settings: OutboxSettings,
    ) -> Result<Self, InvalidSettings> {
        settings.validate()?;
        Ok(Self {
            db,
            registry: Arc::new(registry),
            settings,
        })
    }

    /// Polls until `stop` is cancelled.
    ///
    /// Jobs in flight when `stop` fires get [`OutboxSettings::shutdown_grace`] to finish.
    /// Past it they are abandoned (their tasks are aborted) and their lease expires, so
    /// another consumer retries them: the same path as a crash.
    pub async fn run(&self, stop: CancellationToken) {
        tracing::info!(topics = ?self.registry.topics(), "outbox consumer started");
        while !stop.is_cancelled() {
            let poll = self.run_once();
            tokio::pin!(poll);
            let finished = tokio::select! {
                result = &mut poll => Some(result),
                () = stop.cancelled() => None,
            };
            let result = if let Some(result) = finished {
                result
            } else if let Ok(result) =
                tokio::time::timeout(self.settings.shutdown_grace, poll).await
            {
                result
            } else {
                tracing::warn!(
                    "jobs still running at shutdown were abandoned; they will be retried once their lease expires"
                );
                break;
            };
            let idle = match result {
                Ok(claimed) => claimed == 0,
                Err(error) => {
                    tracing::error!(%error, "outbox poll failed");
                    true
                }
            };
            if idle {
                tokio::select! {
                    () = stop.cancelled() => {}
                    () = tokio::time::sleep(self.settings.poll_interval) => {}
                }
            }
        }
        tracing::info!("outbox consumer stopped");
    }

    /// One poll: dead-letters exhausted jobs, then claims a batch and runs its jobs
    /// concurrently. Returns the number of jobs claimed.
    ///
    /// Dropping the returned future aborts the jobs in flight; their leases then expire
    /// and they are retried.
    pub async fn run_once(&self) -> Result<usize, sqlx::Error> {
        self.dead_letter_exhausted().await?;
        let jobs = self.claim().await?;
        let claimed = jobs.len();

        let mut running = JoinSet::new();
        for job in jobs {
            let consumer = self.clone();
            running.spawn(async move { consumer.process(&job).await });
        }
        while let Some(joined) = running.join_next().await {
            match joined {
                Ok(Ok(_)) => {}
                // The job keeps its lease: once it expires, the job is claimed again.
                Ok(Err(error)) => tracing::error!(%error, "could not record a job outcome"),
                Err(error) => tracing::error!(%error, "job bookkeeping task failed"),
            }
        }
        Ok(claimed)
    }

    async fn claim(&self) -> Result<Vec<Job>, sqlx::Error> {
        sqlx::query_as!(
            Job,
            r#"
            WITH due AS (
                SELECT id
                FROM outbox
                WHERE status = 'pending' AND available_at <= now() AND attempts < $2
                ORDER BY available_at, id
                LIMIT $1
                FOR UPDATE SKIP LOCKED
            )
            UPDATE outbox AS o
            SET attempts = o.attempts + 1,
                available_at = now() + $3 * interval '1 millisecond'
            FROM due
            WHERE o.id = due.id
            RETURNING o.id, o.topic, o.payload, o.idempotency_key,
                      o.attempts AS attempt, o.trace_context
            "#,
            i64::from(self.settings.batch_size),
            i32::from(self.settings.max_attempts),
            millis(self.settings.lease),
        )
        .fetch_all(&self.db)
        .await
    }

    /// Runs one claimed job and records the outcome.
    async fn process(&self, job: &Job) -> Result<Outcome, sqlx::Error> {
        let span = tracing::info_span!(
            "outbox_job",
            job_id = %job.id,
            topic = %job.topic,
            attempt = job.attempt,
        );
        if let Some(serde_json::Value::Object(fields)) = &job.trace_context {
            let carrier = fields
                .iter()
                .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_owned())))
                .collect::<HashMap<_, _>>();
            pfl_platform::telemetry::continue_trace(&span, &carrier);
        }

        async {
            let outcome = match self.run_handler(job).await {
                Ok(()) => self.complete(job).await?,
                Err(error) => self.fail(job, &error).await?,
            };
            match outcome {
                Outcome::Done => tracing::info!("job done"),
                Outcome::Retried => tracing::warn!("job failed, will retry"),
                Outcome::DeadLettered => {
                    tracing::error!("job failed for the last time, dead-lettered");
                }
                Outcome::LeaseLost => {
                    tracing::warn!("lease expired before completion, result dropped");
                }
            }
            Ok(outcome)
        }
        .instrument(span)
        .await
    }

    /// Runs the handler in its own task, so a panic or a hang cannot take the consumer
    /// down. The task is aborted on timeout, and when this future is dropped.
    async fn run_handler(&self, job: &Job) -> Result<(), JobError> {
        let Some(handler) = self.registry.get(&job.topic) else {
            // Retried rather than dead-lettered at once: during a rolling deploy the
            // producer may know a topic before this worker does.
            return Err(JobError::new(format!("no handler for topic {}", job.topic)));
        };
        let owned = job.clone();
        let task = AbortOnDropHandle::new(tokio::spawn(
            async move { handler.handle(&owned).await }.in_current_span(),
        ));
        match tokio::time::timeout(self.settings.handler_timeout(), task).await {
            Ok(Ok(result)) => result,
            Ok(Err(join_error)) if join_error.is_panic() => Err(JobError::new("handler panicked")),
            Ok(Err(_)) => Err(JobError::new("handler was cancelled")),
            Err(_) => Err(JobError::new("handler timed out")),
        }
    }

    async fn complete(&self, job: &Job) -> Result<Outcome, sqlx::Error> {
        let updated = sqlx::query!(
            r#"
            UPDATE outbox
            SET status = 'done', processed_at = now(), last_error = NULL,
                payload = payload - scrub_keys
            WHERE id = $1 AND attempts = $2 AND status = 'pending'
            "#,
            job.id,
            job.attempt,
        )
        .execute(&self.db)
        .await?
        .rows_affected();
        Ok(if updated == 1 {
            Outcome::Done
        } else {
            Outcome::LeaseLost
        })
    }

    async fn fail(&self, job: &Job, error: &JobError) -> Result<Outcome, sqlx::Error> {
        let message = error.for_storage();
        let exhausted = job.attempt >= i32::from(self.settings.max_attempts);
        let updated = if exhausted {
            sqlx::query!(
                r#"
                UPDATE outbox
                SET status = 'dead', dead_lettered_at = now(), last_error = $3,
                    payload = payload - scrub_keys
                WHERE id = $1 AND attempts = $2 AND status = 'pending'
                "#,
                job.id,
                job.attempt,
                message,
            )
            .execute(&self.db)
            .await?
        } else {
            let attempt = u32::try_from(job.attempt).unwrap_or(u32::MAX);
            sqlx::query!(
                r#"
                UPDATE outbox
                SET available_at = now() + $3 * interval '1 millisecond', last_error = $4
                WHERE id = $1 AND attempts = $2 AND status = 'pending'
                "#,
                job.id,
                job.attempt,
                millis(self.settings.backoff.delay(attempt)),
                message,
            )
            .execute(&self.db)
            .await?
        }
        .rows_affected();

        Ok(match (updated, exhausted) {
            (1, true) => Outcome::DeadLettered,
            (1, false) => Outcome::Retried,
            _ => Outcome::LeaseLost,
        })
    }

    /// Dead-letters jobs whose last attempt never reported back (the worker crashed or
    /// the handler outlived its lease) once that lease has expired.
    async fn dead_letter_exhausted(&self) -> Result<u64, sqlx::Error> {
        let swept = sqlx::query!(
            r#"
            UPDATE outbox
            SET status = 'dead',
                dead_lettered_at = now(),
                last_error = coalesce(last_error, 'attempts exhausted without a result'),
                payload = payload - scrub_keys
            WHERE status = 'pending' AND attempts >= $1 AND available_at <= now()
            "#,
            i32::from(self.settings.max_attempts),
        )
        .execute(&self.db)
        .await?
        .rows_affected();
        if swept > 0 {
            tracing::error!(count = swept, "dead-lettered jobs whose attempts ran out");
        }
        Ok(swept)
    }
}

/// Durations travel to SQL as whole milliseconds.
fn millis(duration: Duration) -> f64 {
    // Exact for any delay below 2^53 ms (285,000 years).
    #[expect(clippy::cast_precision_loss, reason = "see comment above")]
    let ms = duration.as_millis() as f64;
    ms
}

#[cfg(test)]
mod tests;
