//! Outbox consumer tests. The `#[sqlx::test]` ones run against a fresh database each,
//! migrated as in production: the api enqueues as `pfl_api`, the consumer runs as
//! `pfl_worker`, and assertions read through the superuser pool. They need
//! `DATABASE_URL` pointing at a throwaway Postgres (`just test-db`, `services/README.md`).

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use pfl_db::outbox::{NewJob, enqueue};
use pfl_db::testing::TestDb;

use super::*;

/// Short lease, so the handler timeout (half the lease) is 100 ms; a retry delay of an
/// hour, so a failed job only comes back when a test fast-forwards it.
fn settings() -> OutboxSettings {
    OutboxSettings {
        batch_size: 10,
        max_attempts: 3,
        backoff: Backoff {
            base: Duration::from_secs(3600),
            max: Duration::from_secs(3600),
        },
        lease: Duration::from_millis(200),
        poll_interval: Duration::from_millis(10),
        shutdown_grace: Duration::from_millis(200),
    }
}

/// For tests that must never see a lease expire, however slow the machine.
fn long_lease() -> OutboxSettings {
    OutboxSettings {
        lease: Duration::from_secs(60),
        ..settings()
    }
}

/// Counts calls per job id.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<HashMap<Uuid, usize>>>);

impl Recorder {
    fn calls(&self, id: Uuid) -> usize {
        self.0.lock().unwrap().get(&id).copied().unwrap_or(0)
    }

    fn total(&self) -> usize {
        self.0.lock().unwrap().values().sum()
    }

    fn snapshot(&self) -> HashMap<Uuid, usize> {
        self.0.lock().unwrap().clone()
    }
}

impl JobHandler for Recorder {
    fn handle<'a>(&'a self, job: &'a Job) -> BoxFuture<'a, Result<(), JobError>> {
        Box::pin(async move {
            *self.0.lock().unwrap().entry(job.id).or_default() += 1;
            Ok(())
        })
    }
}

/// Always fails, counting its calls.
#[derive(Clone, Default)]
struct Failing(Arc<AtomicUsize>);

impl JobHandler for Failing {
    fn handle<'a>(&'a self, _job: &'a Job) -> BoxFuture<'a, Result<(), JobError>> {
        Box::pin(async move {
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(JobError::new("downstream refused"))
        })
    }
}

struct Panicking;

impl JobHandler for Panicking {
    fn handle<'a>(&'a self, _job: &'a Job) -> BoxFuture<'a, Result<(), JobError>> {
        Box::pin(async { explode() })
    }
}

fn explode() -> Result<(), JobError> {
    panic!("handler bug")
}

/// Never finishes; counts how many times it started.
#[derive(Clone, Default)]
struct Hanging(Arc<AtomicUsize>);

impl JobHandler for Hanging {
    fn handle<'a>(&'a self, _job: &'a Job) -> BoxFuture<'a, Result<(), JobError>> {
        Box::pin(async move {
            self.0.fetch_add(1, Ordering::SeqCst);
            std::future::pending().await
        })
    }
}

/// A consumer connected as `pfl_worker`.
fn consumer(
    db: &TestDb,
    topic: &'static str,
    handler: impl JobHandler,
    settings: OutboxSettings,
) -> Consumer {
    let mut registry = HandlerRegistry::new();
    registry.register(topic, handler).unwrap();
    Consumer::new(db.worker.clone(), registry, settings).unwrap()
}

/// Enqueues a job as the api does, connected as `pfl_api`.
async fn add_job(db: &TestDb, topic: &str, key: &str) -> Uuid {
    enqueue(
        &db.api,
        &NewJob {
            topic,
            idempotency_key: key,
            payload: serde_json::json!({ "entry_id": key }),
            trace_context: None,
            scrub_keys: &[],
        },
    )
    .await
    .unwrap()
    .unwrap()
}

#[derive(Debug)]
struct Row {
    status: String,
    attempts: i32,
    last_error: Option<String>,
    due_in_ms: f64,
    processed: bool,
    dead_lettered: bool,
}

async fn row(db: &TestDb, id: Uuid) -> Row {
    let (status, attempts, last_error, due_in_ms, processed, dead_lettered) =
        sqlx::query_as::<_, (String, i32, Option<String>, f64, bool, bool)>(
            "SELECT status, attempts, last_error,
                    (extract(epoch FROM available_at - now()) * 1000)::float8,
                    processed_at IS NOT NULL, dead_lettered_at IS NOT NULL
             FROM outbox WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&db.admin)
        .await
        .unwrap();
    Row {
        status,
        attempts,
        last_error,
        due_in_ms,
        processed,
        dead_lettered,
    }
}

/// Makes a job due now, as if its retry delay or lease had elapsed.
async fn fast_forward(db: &TestDb, id: Uuid) {
    sqlx::query("UPDATE outbox SET available_at = now() WHERE id = $1")
        .bind(id)
        .execute(&db.admin)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_job_is_processed_once(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let recorder = Recorder::default();
    let consumer = consumer(&db, "trade.published", recorder.clone(), long_lease());
    let id = add_job(&db, "trade.published", "trade.published:1").await;

    assert_eq!(consumer.run_once().await.unwrap(), 1);
    assert_eq!(recorder.calls(id), 1);
    let done = row(&db, id).await;
    assert_eq!((done.status.as_str(), done.attempts), ("done", 1));
    assert!(done.processed && !done.dead_lettered && done.last_error.is_none());

    // Nothing left to claim, and a retried request cannot enqueue the job again.
    assert_eq!(consumer.run_once().await.unwrap(), 0);
    let duplicate = NewJob {
        topic: "trade.published",
        idempotency_key: "trade.published:1",
        payload: serde_json::json!({}),
        trace_context: None,
        scrub_keys: &[],
    };
    assert_eq!(enqueue(&db.api, &duplicate).await.unwrap(), None);
    assert_eq!(consumer.run_once().await.unwrap(), 0);
    assert_eq!(recorder.total(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_failing_job_is_retried_with_backoff_then_dead_lettered(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let failing = Failing::default();
    let consumer = consumer(&db, "push.send", failing.clone(), settings());
    let id = add_job(&db, "push.send", "push.send:1").await;

    for attempt in 1..=2 {
        assert_eq!(consumer.run_once().await.unwrap(), 1);
        let retried = row(&db, id).await;
        assert_eq!(
            (retried.status.as_str(), retried.attempts),
            ("pending", attempt)
        );
        assert_eq!(retried.last_error.as_deref(), Some("downstream refused"));
        // Rescheduled about an hour later (the backoff), not after the 200 ms lease.
        assert!(
            retried.due_in_ms > 3_000_000.0,
            "due in {} ms",
            retried.due_in_ms
        );
        assert_eq!(
            consumer.run_once().await.unwrap(),
            0,
            "claimed before its retry time"
        );
        fast_forward(&db, id).await;
    }

    assert_eq!(consumer.run_once().await.unwrap(), 1);
    let dead = row(&db, id).await;
    assert_eq!((dead.status.as_str(), dead.attempts), ("dead", 3));
    assert!(dead.dead_lettered && !dead.processed);
    assert_eq!(dead.last_error.as_deref(), Some("downstream refused"));
    assert_eq!(failing.0.load(Ordering::SeqCst), 3);

    fast_forward(&db, id).await;
    assert_eq!(consumer.run_once().await.unwrap(), 0);
    assert_eq!(failing.0.load(Ordering::SeqCst), 3);
}

#[sqlx::test(migrations = false)]
async fn two_consumers_never_run_the_same_job_twice(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let recorder = Recorder::default();
    let small_batches = OutboxSettings {
        batch_size: 5,
        ..long_lease()
    };
    let first = consumer(&db, "trade.published", recorder.clone(), small_batches);
    let second = consumer(&db, "trade.published", recorder.clone(), small_batches);
    let mut ids = Vec::new();
    for n in 0..40 {
        ids.push(add_job(&db, "trade.published", &format!("trade.published:{n}")).await);
    }

    let mut rounds = 0;
    while recorder.total() < ids.len() {
        let (a, b) = tokio::join!(first.run_once(), second.run_once());
        a.unwrap();
        b.unwrap();
        rounds += 1;
        assert!(rounds < 100, "the queue did not drain");
    }

    let calls = recorder.snapshot();
    assert_eq!(calls.len(), ids.len());
    assert!(
        calls.values().all(|&n| n == 1),
        "a job ran twice: {calls:?}"
    );
    let done: i64 =
        sqlx::query_scalar("SELECT count(*) FROM outbox WHERE status = 'done' AND attempts = 1")
            .fetch_one(&db.admin)
            .await
            .unwrap();
    assert_eq!(done, 40);
}

#[sqlx::test(migrations = false)]
async fn a_row_locked_by_another_transaction_is_skipped(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let recorder = Recorder::default();
    let consumer = consumer(&db, "trade.published", recorder.clone(), long_lease());
    let locked = add_job(&db, "trade.published", "trade.published:locked").await;
    let free = add_job(&db, "trade.published", "trade.published:free").await;

    let mut other = db.admin.begin().await.unwrap();
    sqlx::query("SELECT id FROM outbox WHERE id = $1 FOR UPDATE")
        .bind(locked)
        .execute(&mut *other)
        .await
        .unwrap();

    // Does not wait for the lock: it takes the free job and moves on.
    let claimed = tokio::time::timeout(Duration::from_secs(5), consumer.run_once())
        .await
        .expect("the consumer waited on a locked row")
        .unwrap();
    assert_eq!(claimed, 1);
    assert_eq!((recorder.calls(free), recorder.calls(locked)), (1, 0));
    assert_eq!(row(&db, locked).await.attempts, 0);

    other.rollback().await.unwrap();
    assert_eq!(consumer.run_once().await.unwrap(), 1);
    assert_eq!(recorder.calls(locked), 1);
}

#[sqlx::test(migrations = false)]
async fn a_consumer_whose_lease_expired_cannot_record_a_result(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let consumer = consumer(&db, "trade.published", Recorder::default(), settings());
    let id = add_job(&db, "trade.published", "trade.published:1").await;

    let stale = consumer.claim().await.unwrap().pop().unwrap();
    assert_eq!(stale.attempt, 1);
    // The lease expires and another consumer takes the job over.
    fast_forward(&db, id).await;
    let current = consumer.claim().await.unwrap().pop().unwrap();
    assert_eq!(current.attempt, 2);

    assert_eq!(consumer.complete(&stale).await.unwrap(), Outcome::LeaseLost);
    let error = JobError::new("late failure");
    assert_eq!(
        consumer.fail(&stale, &error).await.unwrap(),
        Outcome::LeaseLost
    );
    let untouched = row(&db, id).await;
    assert_eq!(
        (untouched.status.as_str(), untouched.attempts),
        ("pending", 2)
    );
    assert!(untouched.last_error.is_none());

    assert_eq!(consumer.complete(&current).await.unwrap(), Outcome::Done);
    assert_eq!(row(&db, id).await.status, "done");
}

#[sqlx::test(migrations = false)]
async fn jobs_whose_last_attempt_never_reported_back_are_dead_lettered(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let recorder = Recorder::default();
    let consumer = consumer(&db, "trade.published", recorder.clone(), settings());
    let crashed = add_job(&db, "trade.published", "trade.published:crashed").await;
    let running = add_job(&db, "trade.published", "trade.published:running").await;
    // Both used their last attempt; only the first one's lease has expired.
    sqlx::query(
        "UPDATE outbox SET attempts = 3,
             available_at = CASE WHEN id = $1 THEN now() - interval '1 second'
                                 ELSE now() + interval '1 minute' END",
    )
    .bind(crashed)
    .execute(&db.admin)
    .await
    .unwrap();

    assert_eq!(consumer.run_once().await.unwrap(), 0);
    let dead = row(&db, crashed).await;
    assert_eq!((dead.status.as_str(), dead.attempts), ("dead", 3));
    assert!(dead.dead_lettered);
    assert_eq!(
        dead.last_error.as_deref(),
        Some("attempts exhausted without a result")
    );
    assert_eq!(row(&db, running).await.status, "pending");
    assert_eq!(recorder.total(), 0);
}

#[sqlx::test(migrations = false)]
async fn panics_hangs_and_unknown_topics_fail_only_their_own_job(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let hanging = Hanging::default();
    let recorder = Recorder::default();
    let mut registry = HandlerRegistry::new();
    registry.register("test.panics", Panicking).unwrap();
    registry.register("test.hangs", hanging.clone()).unwrap();
    registry.register("test.works", recorder.clone()).unwrap();
    let consumer = Consumer::new(db.worker.clone(), registry, settings()).unwrap();

    let panics = add_job(&db, "test.panics", "p").await;
    let hangs = add_job(&db, "test.hangs", "h").await;
    let unknown = add_job(&db, "test.unknown", "u").await;
    let works = add_job(&db, "test.works", "w").await;

    assert_eq!(consumer.run_once().await.unwrap(), 4);
    for (id, error) in [
        (panics, "handler panicked"),
        (hangs, "handler timed out"),
        (unknown, "no handler for topic test.unknown"),
    ] {
        let failed = row(&db, id).await;
        assert_eq!((failed.status.as_str(), failed.attempts), ("pending", 1));
        assert_eq!(failed.last_error.as_deref(), Some(error));
    }
    assert_eq!(hanging.0.load(Ordering::SeqCst), 1);
    assert_eq!(recorder.calls(works), 1);
    assert_eq!(row(&db, works).await.status, "done");

    // The consumer is still usable: the failed jobs come back once due.
    fast_forward(&db, panics).await;
    assert_eq!(consumer.run_once().await.unwrap(), 1);
    assert_eq!(row(&db, panics).await.attempts, 2);
}

#[sqlx::test(migrations = false)]
async fn shutdown_abandons_jobs_that_outlive_the_grace_period(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let hanging = Hanging::default();
    let consumer = consumer(&db, "test.hangs", hanging.clone(), long_lease());
    let id = add_job(&db, "test.hangs", "h").await;

    let stop = CancellationToken::new();
    let running = tokio::spawn({
        let stop = stop.clone();
        async move { consumer.run(stop).await }
    });
    while hanging.0.load(Ordering::SeqCst) == 0 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    stop.cancel();
    tokio::time::timeout(Duration::from_secs(5), running)
        .await
        .expect("run() did not return after the grace period")
        .unwrap();

    // Still leased to the abandoned attempt: it is retried once the lease expires.
    let abandoned = row(&db, id).await;
    assert_eq!(
        (abandoned.status.as_str(), abandoned.attempts),
        ("pending", 1)
    );
    assert!(abandoned.due_in_ms > 30_000.0);
}

#[sqlx::test(migrations = false)]
async fn an_idle_consumer_stops_promptly(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let consumer = consumer(&db, "trade.published", Recorder::default(), long_lease());
    let stop = CancellationToken::new();
    let running = tokio::spawn({
        let stop = stop.clone();
        async move { consumer.run(stop).await }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    stop.cancel();
    tokio::time::timeout(Duration::from_secs(2), running)
        .await
        .expect("an idle consumer did not stop")
        .unwrap();
}

#[test]
fn backoff_doubles_up_to_the_cap() {
    let backoff = Backoff {
        base: Duration::from_secs(1),
        max: Duration::from_secs(60),
    };
    let delays: Vec<u64> = (0..=8)
        .map(|attempt| backoff.delay(attempt).as_secs())
        .collect();
    assert_eq!(delays, [1, 1, 2, 4, 8, 16, 32, 60, 60]);
}

#[test]
fn backoff_never_overflows() {
    let backoff = Backoff {
        base: Duration::from_secs(1),
        max: Duration::from_mins(15),
    };
    for attempt in [31, 32, 33, 64, u32::MAX] {
        assert_eq!(
            backoff.delay(attempt),
            Duration::from_mins(15),
            "attempt {attempt}"
        );
    }
    let huge = Backoff {
        base: Duration::MAX,
        max: Duration::MAX,
    };
    assert_eq!(huge.delay(10), Duration::MAX);
}

#[test]
fn stored_errors_are_truncated_on_a_char_boundary() {
    let long = JobError::new("é".repeat(MAX_ERROR_LEN + 10));
    let stored = long.for_storage();
    assert_eq!(stored.chars().count(), MAX_ERROR_LEN);
    assert_eq!(JobError::new("short").for_storage(), "short");
}

#[test]
fn a_topic_has_at_most_one_handler() {
    let mut registry = HandlerRegistry::new();
    registry
        .register("trade.published", Recorder::default())
        .unwrap();
    assert!(
        registry
            .register("trade.published", Recorder::default())
            .is_err()
    );
    registry.register("push.send", Recorder::default()).unwrap();
    assert_eq!(
        registry.topics().into_iter().collect::<Vec<_>>(),
        ["push.send", "trade.published"]
    );
}

#[test]
fn settings_that_cannot_work_are_refused() {
    assert_eq!(OutboxSettings::default().validate(), Ok(()));
    let cases = [
        (
            OutboxSettings {
                batch_size: 0,
                ..settings()
            },
            InvalidSettings::EmptyBatch,
        ),
        (
            OutboxSettings {
                max_attempts: 0,
                ..settings()
            },
            InvalidSettings::NoAttempts,
        ),
        (
            OutboxSettings {
                lease: Duration::from_millis(1),
                ..settings()
            },
            InvalidSettings::LeaseTooShort,
        ),
    ];
    for (invalid, expected) in cases {
        assert_eq!(invalid.validate(), Err(expected));
    }
}

#[sqlx::test(migrations = false)]
async fn finished_jobs_forget_the_keys_their_producer_marked(pool: PgPool) {
    let db = TestDb::new(pool).await;
    let recorder = Recorder::default();
    let failing = Failing::default();
    let mut registry = HandlerRegistry::new();
    registry.register("test.works", recorder.clone()).unwrap();
    registry.register("test.fails", failing.clone()).unwrap();
    let one_attempt = OutboxSettings {
        max_attempts: 1,
        ..long_lease()
    };
    let consumer = Consumer::new(db.worker.clone(), registry, one_attempt).unwrap();

    let mut ids = Vec::new();
    for topic in ["test.works", "test.fails"] {
        let job = NewJob {
            topic,
            idempotency_key: topic,
            payload: serde_json::json!({
                "template": "magic_link",
                "to": "camille@example.test",
                "params": { "link": "https://localhost:8443/fr/auth/magic?token=secret" },
            }),
            trace_context: None,
            scrub_keys: &["to", "params"],
        };
        ids.push(enqueue(&db.api, &job).await.unwrap().unwrap());
    }
    assert_eq!(consumer.run_once().await.unwrap(), 2);

    for (id, status) in ids.into_iter().zip(["done", "dead"]) {
        let (actual, payload): (String, serde_json::Value) =
            sqlx::query_as("SELECT status, payload FROM outbox WHERE id = $1")
                .bind(id)
                .fetch_one(&db.admin)
                .await
                .unwrap();
        assert_eq!(actual, status);
        assert_eq!(
            payload,
            serde_json::json!({ "template": "magic_link" }),
            "{status}"
        );
    }
}

#[test]
fn a_job_names_the_user_it_acts_for() {
    let job = |payload: serde_json::Value| Job {
        id: Uuid::nil(),
        topic: "test.user".to_owned(),
        payload,
        idempotency_key: "k".to_owned(),
        attempt: 1,
        trace_context: None,
    };
    let user = Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
    assert_eq!(
        job(serde_json::json!({ "user_id": "01234567-89ab-cdef-0123-456789abcdef" }))
            .acting_user()
            .unwrap(),
        Some(pfl_db::UserId::new(user))
    );
    assert_eq!(job(serde_json::json!({})).acting_user().unwrap(), None);
    assert_eq!(
        job(serde_json::json!({ "user_id": null }))
            .acting_user()
            .unwrap(),
        None
    );
    for bad in [serde_json::json!("not-a-uuid"), serde_json::json!(42)] {
        assert!(
            job(serde_json::json!({ "user_id": bad }))
                .acting_user()
                .is_err()
        );
    }
}
