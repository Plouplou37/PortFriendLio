# ADR-0005: PostgreSQL as the only database

Status: Accepted
Date: 2026-12-01

## Context

PortFriendLio's data is deeply relational: users belong to circles, share portfolios, log trades, follow portfolios and comment in threads. Several operations must be **atomic**: confirming a trade updates the ledger and schedules notifications together. The product also needs a full, tamper-evident history (no deletions, visible corrections), and the budget rules out running many datastores.

## Options considered

- **A document database (MongoDB, Firestore).** Flexible schemas, but relations between users, circles and portfolios become manual joins, and multi-document transactions are weaker or costlier.
- **PostgreSQL plus extra stores** (Redis for queues and pub/sub, a separate search engine…). Each piece is specialised, but each is one more thing to run, secure and back up.
- **PostgreSQL alone.** A relational model with real transactions and constraints, plus features that replace extra infrastructure at our scale.

## Decision

**PostgreSQL is the single datastore.** We lean on its features instead of adding services:

- **Transactions and constraints** for atomic, consistent writes.
- **Append-only tables** for the ledger ([ADR-0009](0009-ledger-and-projections.md)).
- **A job queue** with `FOR UPDATE SKIP LOCKED` ([ADR-0011](0011-transactional-outbox-postgres-queue.md)).
- **LISTEN/NOTIFY** for lightweight change notifications. The realtime chat uses it ([ADR-0017](0017-realtime-websocket-listen-notify.md)).
- **Row-level security (RLS)** as a second safety net for "who can see what", behind the API's own checks.

Postgres is never exposed outside its private network ([ADR-0012](0012-network-segmentation-single-entry.md)).

## Consequences

- ✅ One system to operate, secure and back up.
- ✅ Strong consistency for money-related operations.
- ✅ No Redis, RabbitMQ or Kafka needed at pilot scale.
- ➖ Postgres becomes a single point of failure, so backups and restore tests matter (decision pending).
- ➖ A Postgres-based queue and pub/sub would need revisiting at much larger scale. That's acceptable for the foreseeable future.
