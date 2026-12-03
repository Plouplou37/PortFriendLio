# ADR-0003: Rust backend with Axum and SQLx

Status: Accepted
Date: 2026-12-01

## Context

The backend holds every business rule: weights, suggested orders, encryption of amounts, authorization. It must be correct with money, secure, and cheap to run. The founder wanted to learn Rust, and the project is a public showcase.

## Options considered

**Language**
- **TypeScript everywhere.** One language and the fastest to write, but money handling and cryptography are weaker, and it shows less range.
- **Rust.** Exact decimals, strong crypto and passkey libraries, very low memory use (good for a €30/month box), and errors caught at compile time. The cost is a learning curve and slower early development.

**Web framework**
- **Actix Web.** Mature, stable 4.x API, slightly faster in benchmarks (invisible at our scale), its own middleware system, and an actor-model heritage that adds concepts.
- **Axum.** Built by the Tokio team on the Tower middleware ecosystem, the same family as the database driver, HTTP client and logging libraries. Handlers are plain async functions with typed "extractors", and it's easy to test without a running server. Its API is still 0.x, so some upgrades will need small fixes.

**Database access**
- **Diesel.** A mature query builder with compile-time types, but synchronous by default, with heavy compile times and hard-to-read errors.
- **SeaORM.** A convenient ORM, but queries are mostly checked at runtime, and you get less control over Postgres features.
- **SQLx.** You write plain SQL, **checked against the real schema at compile time**. It's async and native to the Tokio ecosystem.

## Decision

**Rust**, with **Axum** for HTTP and **SQLx** for the database.

SQLx fits because we rely on Postgres-specific features: row-level security, LISTEN/NOTIFY, `FOR UPDATE SKIP LOCKED` for the job queue ([ADR-0011](0011-transactional-outbox-postgres-queue.md)), and append-only tables ([ADR-0009](0009-ledger-and-projections.md)). Amounts are encrypted anyway ([ADR-0007](0007-app-level-envelope-encryption.md)), so an ORM's numeric conveniences would not help.

## Consequences

- ✅ One coherent library family (Tokio, Tower, SQLx, reqwest, tracing).
- ✅ SQL mistakes are compile errors. CI compiles without a database by using SQLx's saved query metadata.
- ✅ Small memory footprint for `api`, `worker` and `importer`.
- ➖ More hand-written SQL for simple CRUD.
- ➖ Rust slows early iteration. Axum's 0.x API may need occasional migration work.
- ➖ Two languages in the repo (Rust and TypeScript). [ADR-0004](0004-nextjs-ui-only-generated-api-client.md) handles the shared types.
