# Architecture Decision Records

This folder records the **significant architecture decisions** behind PortFriendLio: the concepts, patterns, infrastructure and security choices, with the reasoning and trade-offs behind each one.

## What is an ADR?

An **Architecture Decision Record** is a short document that captures **one** decision:

- **Context**: the problem and the constraints at the time.
- **Options considered**: the realistic alternatives, with honest trade-offs.
- **Decision**: what we chose.
- **Consequences**: what gets better and what gets harder.

ADRs are **immutable history**. When a decision changes, we don't rewrite the old ADR. We add a new one that supersedes it, and set the old one's status to `Superseded by ADR-XXXX`. See [ADR-0001](0001-record-architecture-decisions.md).

## How to add an ADR

1. Copy the structure of an existing ADR into `NNNN-short-kebab-title.md`, using the next number.
2. Fill in `Status` (`Proposed` while under discussion, then `Accepted`), the `Date` and the four sections. Keep it to about one page and explain concepts in plain words.
3. Add a row to the index below.
4. If it replaces an earlier decision, update that ADR's status to `Superseded by ADR-NNNN`.
5. Open a pull request. The ADR is reviewed like code.

## Index

| # | Title | Status |
|---|---|---|
| [0001](0001-record-architecture-decisions.md) | Record architecture decisions | Accepted |
| [0002](0002-services-split-by-role-docker-compose.md) | Services split by role, orchestrated with Docker Compose | Accepted |
| [0003](0003-rust-backend-axum-sqlx.md) | Rust backend with Axum and SQLx | Accepted |
| [0004](0004-nextjs-ui-only-generated-api-client.md) | Next.js is UI only, with a generated API client | Accepted |
| [0005](0005-postgresql.md) | PostgreSQL as the only database | Accepted |
| [0006](0006-passwordless-two-factor-auth.md) | Passwordless two-factor authentication | Accepted |
| [0007](0007-app-level-envelope-encryption.md) | Application-level envelope encryption of amounts | Accepted |
| [0008](0008-exact-decimal-money.md) | Exact decimal arithmetic for money | Accepted |
| [0009](0009-ledger-and-projections.md) | An append-only ledger with projections | Accepted |
| [0010](0010-hexagonal-ports-and-adapters.md) | Hexagonal architecture (ports and adapters) | Accepted |
| [0011](0011-transactional-outbox-postgres-queue.md) | Transactional outbox and a job queue in Postgres | Accepted |
| [0012](0012-network-segmentation-single-entry.md) | Network segmentation with a single public entry point | Accepted |
| [0013](0013-local-first-deployment-dev-prod-parity.md) | Local-first deployment with dev/prod parity | Accepted |
| [0014](0014-i18n-and-theming.md) | Internationalisation (FR/EN) and light/dark theming | Accepted |
| [0015](0015-public-demo-with-fake-data.md) | A public demo with made-up data | Accepted |
| [0016](0016-ci-quality-gates.md) | CI quality gates | Accepted |
| [0017](0017-realtime-websocket-listen-notify.md) | Real-time updates over WebSocket, fanned out with Postgres LISTEN/NOTIFY | Accepted |
| [0018](0018-observability-opentelemetry.md) | Observability with OpenTelemetry, with built-in redaction | Accepted |
| [0019](0019-backups-and-master-key.md) | Backups, recovery targets and master-key safekeeping | Accepted |
| [0020](0020-threat-model-and-authorization.md) | Threat model (STRIDE) and central authorization | Accepted |
| [0021](0021-ai-file-reading-claude-opt-in.md) | Opt-in AI file reading with Claude, behind three locks | Accepted |
| [0022](0022-market-data-eodhd-ecb.md) | Market data from EODHD, ECB rates and OpenFIGI, cached nightly | Accepted |
| [0023](0023-invite-only-accounts-founder-bootstrap.md) | Invite-only accounts and founder bootstrap | Accepted |
| [0024](0024-server-side-sessions-step-up-reauth.md) | Server-side sessions with step-up re-authentication | Accepted |
| [0025](0025-row-level-security-three-db-roles.md) | Row-level security with three database roles | Accepted |
| [0026](0026-invitation-links-admin-approval.md) | Invitation links with admin approval | Accepted |
| [0027](0027-contract-first-api.md) | Contract-first API | Accepted |

## Pending decisions

These are still open and will get their own ADRs once settled:

- **Hosting** for the pilot and the public demo, once friends need to connect.

Open follow-ups that are not architecture decisions: Lio's final artwork (fix list in `docs/BRAND.md`), and checking the AI provider's and market-data provider's terms before the pilot.
