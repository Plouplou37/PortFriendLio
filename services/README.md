# PortFriendLio services (Rust)

The backend: one Cargo workspace, three binaries, four libraries. The why lives in the
ADRs ([0003](../docs/adr/0003-rust-backend-axum-sqlx.md) Rust/axum/sqlx,
[0007](../docs/adr/0007-app-level-envelope-encryption.md) encryption,
[0008](../docs/adr/0008-exact-decimal-money.md) money,
[0011](../docs/adr/0011-transactional-outbox-postgres-queue.md) outbox,
[0012](../docs/adr/0012-network-segmentation-single-entry.md) networks); the runtime
contract (ports, health, secrets, container rules) lives in
[`docs/SERVICE_CONTRACTS.md`](../docs/SERVICE_CONTRACTS.md).

## Crate map

| Crate | Kind | What it holds |
|---|---|---|
| `pfl-domain` | lib | The pure model: exact-decimal money, ISINs, portfolio weights, suggested orders, validation of imported lines. No I/O, no clock. |
| `pfl-crypto` | lib | Envelope encryption: AES-256-GCM per-user data keys wrapped by the master key, with associated data binding each ciphertext to its owner, table, column and row. |
| `pfl-db` | lib | Postgres pool with per-statement timeouts, the embedded migrations, row-level security plumbing (`rls::with_user`), the outbox producer (`enqueue`, the `email.send` job contract), and test support behind the `testing` feature. |
| `pfl-platform` | lib | Runtime plumbing: env config with the `_FILE` secret convention, JSON logs and OTLP traces, the HTTP middleware stack, the `healthcheck` probe, graceful shutdown. |
| `pfl-api` → `api` | bin | The HTTP API on `:8080`, connected as `pfl_api`: sessions, the authorization layer, the wave-2 contract (`/api/openapi.json`, OpenAPI 3.1). Also `api migrate` (the one-shot migration job, as `pfl_migrator`) and `api admin create-founder`. Never migrates while serving. |
| `pfl-worker` → `worker` | bin | The outbox consumer, with `/health` on `:8081`, connected as `pfl_worker`. Leased claims with `SKIP LOCKED`, fenced completion, backoff, dead letters, payload scrubbing; the `email.send` handler interface. Never migrates. |
| `pfl-importer` → `importer` | bin | The sandboxed file reader on `:8090`: `/health`, and the bearer-protected `POST /internal/extract` behind the AI-reader port. AI reading is disabled in wave 1 (`503 ai_reader_disabled`). |

Dependency rules, enforced by tests and by [`deny.toml`](deny.toml):

```text
api ────┬──> db ──> (sqlx)          importer ──> domain
        ├──> crypto ──> (aes-gcm)            └─> platform
        ├──> platform
worker ─┴──> (same as api)          importer never links sqlx, pfl-db, pfl-crypto or aes-gcm
```

- `pfl-importer` parses untrusted files, so it must not even link database or key code:
  `crates/importer/tests/boundaries.rs` checks its `cargo tree`, and `cargo deny check bans`
  allows those crates only under the api, the worker and `pfl-db`.
- `pfl-platform` never depends on `pfl-crypto`, which is why the api and the worker each
  load the master key themselves.
- `pfl-domain` depends on nothing that does I/O.

## Prerequisites

- [rustup](https://rustup.rs): the toolchain (1.100.1, with `rustfmt` and `clippy`) comes
  from [`rust-toolchain.toml`](rust-toolchain.toml) and installs itself on first use.
- Docker, for the test database and the images.
- `sqlx-cli` 0.9 (`cargo install sqlx-cli --locked`) and `cargo-deny`
  (`cargo install cargo-deny --locked`).

## Test locally

Integration tests (`#[sqlx::test(migrations = false)]` plus `pfl_db::testing::TestDb`) get
a fresh database each, set up as in production: the helper creates the roles
`pfl_migrator`, `pfl_api` and `pfl_worker` (with the fixed password `pfl-test-only`),
applies the migrations as `pfl_migrator`, and the tests query as `pfl_api` and
`pfl_worker`, under row-level security. They need a Postgres 19 superuser they can create
databases and roles with, on a **throwaway** cluster: never the stack's database, whose
roles have real passwords.

```sh
just test-db      # in-memory Postgres on 127.0.0.1:55439 (infra/compose.dev.yaml, profile test)
export DATABASE_URL=postgres://pfl_test:pfl-test-only@127.0.0.1:55439/pfl_test
```

`just test-rust` does both. Then, from `services/`, the same gates as CI:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
SQLX_OFFLINE=true cargo test --workspace --locked
cargo deny check
```

`just down` stops the test database (its data lives in memory and is gone).

## Change a query or the schema

SQL in `query!` macros is checked at compile time. CI and the Docker build compile with
`SQLX_OFFLINE=true` against the committed cache in [`.sqlx/`](.sqlx), so after adding or
editing a query, refresh it against the test database (it creates the roles, applies the
migrations and runs `cargo sqlx prepare --workspace -- --all-targets`):

```sh
just sqlx-prepare
git add .sqlx
```

A stale cache fails the build rather than shipping an unchecked query.

Migrations are forward-only: add a new file with `sqlx migrate add <name>`
(`--source migrations`), never edit one that has been merged. Only the one-shot
`migrate` job applies them (`api migrate`, as `pfl_migrator`, under a Postgres advisory
lock); Compose starts the api and the worker after it succeeds, and
`/api/health/ready` answers 503 when the schema doesn't match the build. A migration that
adds a table also adds its row-level security and grants: see the conventions in
[`docs/SERVICE_CONTRACTS.md` §10](../docs/SERVICE_CONTRACTS.md#10-api-conventions-sessions-authorization-row-level-security).

## Run a service natively

Configuration is environment variables only; secrets can also come from files
(`X_FILE=/path`, trailing whitespace trimmed). For example, against the test database,
after `just sqlx-prepare` (which created the roles and applied the migrations there):

```sh
openssl rand -base64 32 > /tmp/pfl-master-key   # never reuse a real key for local work
DATABASE_URL=postgres://pfl_api:pfl-test-only@127.0.0.1:55439/pfl_test \
APP_MASTER_KEY_FILE=/tmp/pfl-master-key \
INTERNAL_TOKEN=$(openssl rand -hex 32) LOG_FORMAT=pretty \
cargo run --bin api
```

`api admin create-founder --email <address> --display-name <name>` takes the same
`DATABASE_URL` (as `pfl_api`), `APP_MASTER_KEY_FILE` and `PUBLIC_ORIGIN`; on the stack,
`just founder` runs it.

`LOG_FORMAT=pretty` gives human-readable logs; set `OTEL_EXPORTER_OTLP_ENDPOINT` (for
example `http://127.0.0.1:4318` with `just up-obs`) to export traces. Every binary also
has a `healthcheck` subcommand, which the container health checks use.

## Build the images

```sh
docker build --build-arg BIN=api      -t portfriendlio/api      services/
docker build --build-arg BIN=worker   -t portfriendlio/worker   services/
docker build --build-arg BIN=importer -t portfriendlio/importer services/
```

Each image is distroless (no shell), holds one binary at `/app/<bin>`, and runs as any
uid on a read-only root filesystem. Its `HEALTHCHECK` runs `/app/<bin> healthcheck`.
