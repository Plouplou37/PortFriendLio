# ADR-0018: Observability with OpenTelemetry, with built-in redaction

Status: Accepted
Date: 2026-12-01

## Context

PortFriendLio is spread across several services: `web`, `api`, `worker` and `importer` ([ADR-0002](0002-services-split-by-role-docker-compose.md)). Many actions run asynchronously through the outbox ([ADR-0011](0011-transactional-outbox-postgres-queue.md)). When something goes wrong ("I confirmed a trade but my followers got no notification"), we need to see inside the system:

- **Logs**: the logbook. What happened, when, and in which service.
- **Metrics**: the dashboard counters. Request rates, error rates, queue length, job durations.
- **Traces**: package tracking. One request followed across `web` → `api` → outbox → `worker`, with the time spent at each step.

There's a privacy constraint: logs are a classic leak. If a log line contains an amount, the encryption of [ADR-0007](0007-app-level-envelope-encryption.md) is pointless.

## Options considered

- **Plain text logs only.** Easy, but there's no way to follow a request across services, and they're hard to search.
- **A vendor-specific SaaS agent.** Powerful, but it costs money, sends data outside the machine, and locks us in.
- **OpenTelemetry (OTel).** The open, vendor-neutral standard for logs, metrics and traces. Every service emits the same format, and any compatible backend can display it.

## Decision

- All services emit **OpenTelemetry** logs, metrics and traces. Rust uses the `tracing` ecosystem with an OTel exporter; Next.js uses the OTel Node SDK.
- Logs are **structured JSON** (one event per line, with named fields), never free-form strings.
- **Trace ids propagate through the outbox:** each outbox job stores the trace context of the request that created it, so the worker's work shows up in the same trace as the original action.
- A **local dashboard stack** (collector + UI) lives in Docker Compose under a dedicated **profile**. It's started only on demand (`docker compose --profile observability up`), so it costs nothing day to day ([ADR-0013](0013-local-first-deployment-dev-prod-parity.md)).
- **Mandatory automatic redaction:** amounts, quantities, prices, cash balances, follow budgets and personal data (emails, names, IPs) are **never** written to logs, traces or metrics. Sensitive fields use types whose debug and log output is masked (`[REDACTED]`), and a test fails if a known sensitive field appears unmasked. Logs never contain what [ADR-0007](0007-app-level-envelope-encryption.md) encrypts.

## Consequences

- ✅ One request can be followed end to end, even across asynchronous jobs.
- ✅ A vendor-neutral standard: we can switch dashboards or move to a hosted backend later without touching the code.
- ✅ Privacy by construction: amounts can't leak through logs, even by accident.
- ✅ Zero cost: the dashboard only runs when needed.
- ➖ Some setup in every service, and more care when adding new fields: anything sensitive must use the redacted types.
- ➖ Redaction can make some debugging harder. We see that a trade was processed, not for how much. That's an accepted trade-off.
