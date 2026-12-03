# ADR-0002: Services split by role, orchestrated with Docker Compose

Status: Accepted
Date: 2026-12-01

## Context

PortFriendLio needs a web UI, an API with business rules, background jobs (nightly prices, reminders, notifications) and a way to read **untrusted uploaded files** (screenshots, PDFs, CSVs). The founder wanted Docker and Docker Compose, and was initially drawn to microservices.

Constraints: around 10 pilot users, a budget of €30/month at most, one developer, and some operations that must be atomic (a confirmed trade updates holdings and cash and schedules notifications together).

## Options considered

- **One microservice per domain** (circles, portfolios, trades, notifications…), each with its own database. Independent scaling and deployment in theory. In practice: distributed transactions for what is one action, network failures between services, roughly 3× the memory on a small budget, and much harder testing. All cost, no benefit at our scale.
- **A single monolith** (one process for everything). The simplest, but slow jobs would compete with HTTP requests, and parsing untrusted files would run in the same process as the database keys.
- **Services split by *role*, not by domain.** A few processes, each with a distinct job, sharing one codebase and one database where atomicity matters.

## Decision

We split services by **role**, all defined in one Docker Compose file:

| Service | Role |
|---|---|
| `web` | Next.js, screens only ([ADR-0004](0004-nextjs-ui-only-generated-api-client.md)) |
| `api` | Rust, all business rules, auth, database access |
| `worker` | Rust, scheduled and deferred jobs ([ADR-0011](0011-transactional-outbox-postgres-queue.md)) |
| `importer` | Rust, reads uploaded files, **isolated** from the database and keys ([ADR-0012](0012-network-segmentation-single-entry.md)) |
| `postgres` | the database ([ADR-0005](0005-postgresql.md)) |
| `caddy` | reverse proxy, HTTPS, the single public entry |

Inside `api`, each domain (circles, portfolios, trades, following, chat) is a separate module with explicit boundaries, so it could become its own service later if a real need appears.

## Consequences

- ✅ One atomic database transaction covers "save the trade and schedule its side effects".
- ✅ The `importer` is a real security boundary: a malicious PDF that exploits a parser reaches nothing valuable.
- ✅ Fits comfortably on a small machine. The same Compose file runs locally and later on a server ([ADR-0013](0013-local-first-deployment-dev-prod-parity.md)).
- ➖ It isn't "microservices" in the buzzword sense. Domain boundaries are enforced by module discipline, not by the network.
- ➖ `api` is the biggest service and must stay well structured to avoid becoming a tangle.
