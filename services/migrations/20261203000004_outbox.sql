-- Transactional outbox and job queue (ADR-0011).
--
-- A business change and the jobs it implies are written in the same transaction. The
-- worker claims jobs with FOR UPDATE SKIP LOCKED and a lease (`available_at` is pushed
-- forward on claim), retries with exponential backoff and dead-letters a job once its
-- attempts are exhausted. Delivery is at least once, so handlers are idempotent.
-- Payloads carry ids only, never amounts or personal data (ADR-0017, ADR-0018).

CREATE TABLE outbox (
    id               uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    topic            text        NOT NULL
        CHECK (topic ~ '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$'),
    payload          jsonb       NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(payload) = 'object'),
    -- Producers derive it from the business event, e.g. 'trade.published:<entry id>', so
    -- retrying the same request never enqueues the same job twice.
    idempotency_key  text        NOT NULL
        CHECK (char_length(idempotency_key) BETWEEN 1 AND 200),
    -- W3C trace context of the request that created the job, so the worker's span joins
    -- the original trace (ADR-0018).
    trace_context    jsonb
        CHECK (trace_context IS NULL OR jsonb_typeof(trace_context) = 'object'),
    status           text        NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'done', 'dead')),
    attempts         integer     NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    available_at     timestamptz NOT NULL DEFAULT now(),
    last_error       text        CHECK (char_length(last_error) <= 2000),
    created_at       timestamptz NOT NULL DEFAULT now(),
    processed_at     timestamptz,
    dead_lettered_at timestamptz,
    CONSTRAINT outbox_idempotency_key_unique UNIQUE (idempotency_key),
    CONSTRAINT outbox_done_has_processed_at
        CHECK ((status = 'done') = (processed_at IS NOT NULL)),
    CONSTRAINT outbox_dead_has_dead_lettered_at
        CHECK ((status = 'dead') = (dead_lettered_at IS NOT NULL))
);

-- The claim query reads the oldest available pending jobs first.
CREATE INDEX outbox_claimable_idx ON outbox (available_at, id) WHERE status = 'pending';

-- Operators list dead letters to inspect and replay them.
CREATE INDEX outbox_dead_idx ON outbox (dead_lettered_at) WHERE status = 'dead';

COMMENT ON TABLE outbox IS
    'Side effects to run after a commit (ADR-0011). Payloads hold ids only, never amounts.';
COMMENT ON COLUMN outbox.available_at IS
    'Earliest time the job may be claimed: creation, retry time, or the end of the current lease.';
