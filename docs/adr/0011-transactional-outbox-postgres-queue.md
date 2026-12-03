# ADR-0011: Transactional outbox and a job queue in Postgres

Status: Accepted
Date: 2026-12-01

## Context

When a friend confirms a trade, several things must follow:

- notify the people following that portfolio (push, with email as a fallback);
- open a discussion thread in each circle where the portfolio is shared;
- update projections ([ADR-0009](0009-ledger-and-projections.md)).

Doing all of this inside the HTTP request is **slow**, because the user waits on push services, and **fragile**. If the push service is down, should the trade fail? If the process crashes right after saving the trade, followers are never notified, and nobody knows.

## Options considered

- **Do everything synchronously in the request.** Simple, but slow and loses side effects on crashes.
- **Publish to a message broker** (Redis, RabbitMQ, Kafka) after saving. Decoupled, but the database write and the publish are two separate systems: one can succeed while the other fails, which is the "dual write" problem. It's also one more service to run.
- **Transactional outbox.** Write the side-effect request into an **outbox table in the same database transaction** as the business change. A separate worker processes it later.

## Decision

- Confirming a trade writes, **in one transaction**, both the ledger entry and one or more **outbox jobs** ("notify followers of trade #42", "create circle threads for trade #42"). Either both exist or neither does.
- The **`worker`** service claims jobs with `SELECT … FOR UPDATE SKIP LOCKED`, so several workers never take the same job. It runs each job and retries with backoff on failure.
- Delivery is **at least once**: after a crash a job may run twice. Every handler is therefore **idempotent**: it checks "already done?" before acting, so a follower never gets the same push twice.
- The queue lives **in Postgres**. No Redis, RabbitMQ or Kafka.

An analogy: in a restaurant, the waiter pins the order ticket on the rail at the same moment the bill is written, and the kitchen takes tickets in turn. If an oven breaks, the ticket stays on the rail until the dish is made.

## Consequences

- ✅ No lost notifications, and no notifications for trades that were never saved.
- ✅ Fast responses: the user gets confirmation immediately.
- ✅ One fewer service to run and back up, which fits the budget ([ADR-0005](0005-postgresql.md)).
- ➖ Side effects are eventually consistent: a notification arrives seconds later, not instantly.
- ➖ Every handler must be written to be idempotent, and tested for it.
- ➖ A Postgres queue has throughput limits that a dedicated broker doesn't. They are far above pilot scale.
