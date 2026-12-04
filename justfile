# PortFriendLio task runner: run `just` to list the recipes.
#
# Runs in bash: Git Bash on Windows (start `just` from Git Bash, not PowerShell,
# where `bash` may resolve to WSL), bash on Linux and macOS.
# Setup and day-to-day usage: docs/RUNBOOK.md.

set shell := ["bash", "-euo", "pipefail", "-c"]
# Load the optional root .env into every recipe (Compose interpolation, ports, RUST_LOG…).
set dotenv-load := true

compose := "docker compose -f infra/compose.yaml"
compose_dev := compose + " -f infra/compose.dev.yaml"
# Container-side paths passed to docker must not be rewritten by Git Bash.
export MSYS_NO_PATHCONV := "1"

# List the recipes
default:
    @just --list --unsorted

# ── Setup ────────────────────────────────────────────────────────────────────

# Create the missing local secrets in infra/secrets/ (never overwrites)
[group('setup')]
gen-secrets:
    bash infra/scripts/gen-secrets.sh

# Export Caddy's local root CA to ./caddy-local-root.crt (git-ignored), to trust it once
[group('setup')]
ca-cert:
    {{ compose }} cp caddy:/data/caddy/pki/authorities/local/root.crt caddy-local-root.crt
    @echo "Wrote caddy-local-root.crt. Trust it as described in docs/RUNBOOK.md, then delete the file."

# ── Full stack (Docker Compose) ──────────────────────────────────────────────

# Build and start the whole stack, wait until every service is healthy
[group('stack')]
up: gen-secrets
    {{ compose }} up -d --build --wait
    @echo "PortFriendLio is up: https://localhost:${PFL_HTTPS_PORT:-8443}"

# Same as `up`, plus Grafana/OTel (lgtm) and telemetry export from every service
[group('stack')]
up-obs: gen-secrets
    OTEL_EXPORTER_OTLP_ENDPOINT=http://lgtm:4318 {{ compose }} --profile observability up -d --build --wait
    @echo "Grafana: http://127.0.0.1:${PFL_GRAFANA_PORT:-3001}"

# Stop and remove the containers (data volumes are kept)
[group('stack')]
down:
    {{ compose_dev }} --profile '*' down --remove-orphans

# Follow the logs, e.g. `just logs api worker`
[group('stack')]
logs *services:
    {{ compose }} --profile '*' logs --follow --tail=100 {{ services }}

# Show the containers and their health
[group('stack')]
ps:
    {{ compose }} --profile '*' ps

# Open psql in the database container
[group('stack')]
psql:
    {{ compose }} exec postgres psql --username=portfriendlio --dbname=portfriendlio

# Delete everything: containers, the database volume and Caddy's local CA (secrets are kept)
[group('stack')]
[confirm("This deletes the database and Caddy's local CA (you will have to trust it again). Continue? [y/N]")]
nuke:
    {{ compose_dev }} --profile '*' down --volumes --remove-orphans
    @echo "Stack and volumes removed. infra/secrets/ was kept; delete it by hand to rotate every secret."

# ── Native development ───────────────────────────────────────────────────────

# Start only Postgres, published on 127.0.0.1:${PFL_DB_PORT:-5432} for cargo/sqlx on the host
[group('dev')]
dev-db: gen-secrets
    {{ compose_dev }} up -d --wait postgres
    @echo "Postgres on 127.0.0.1:${PFL_DB_PORT:-5432} (user portfriendlio, password in infra/secrets/db_password.txt)"

# Run every test suite (Rust needs the dev database)
[group('dev')]
test: test-rust test-web

# Rust tests, against the dev database
[group('dev')]
test-rust: dev-db
    cd services && \
      DATABASE_URL="${DATABASE_URL:-postgres://portfriendlio:$(cat ../infra/secrets/db_password.txt)@localhost:${PFL_DB_PORT:-5432}/portfriendlio}" \
      SQLX_OFFLINE=true cargo test --workspace --locked

# Web unit tests
[group('dev')]
test-web:
    pnpm test

# Every linter and type check, as in CI
[group('dev')]
lint: lint-rust lint-web

# Rust: rustfmt check and clippy with warnings as errors
[group('dev')]
lint-rust:
    cd services && cargo fmt --all --check
    cd services && cargo clippy --workspace --all-targets --locked -- -D warnings

# Web: ESLint and the TypeScript compiler
[group('dev')]
lint-web:
    pnpm lint
    pnpm typecheck

# Format the Rust and web code
[group('dev')]
fmt:
    cd services && cargo fmt --all
    pnpm run --if-present format

# Browser end-to-end tests against the full stack (they expect the API and database healthy)
[group('dev')]
e2e: up
    E2E_FULL_STACK=1 BASE_URL="${BASE_URL:-https://localhost:${PFL_HTTPS_PORT:-8443}}" pnpm e2e

# Refresh the web client from the API's OpenAPI spec (run after changing an API route; CI checks it)
[group('dev')]
openapi:
    cd services && cargo run --package pfl-api --bin api --locked --quiet -- openapi > ../packages/api-client/openapi.json
    pnpm --filter @portfriendlio/api-client exec prettier --write openapi.json
    pnpm --filter @portfriendlio/api-client generate

# ── Infrastructure checks ────────────────────────────────────────────────────

# Validate Compose, the Caddyfile, the Squid config and the GitHub workflows
[group('infra')]
check-infra: gen-secrets
    {{ compose_dev }} --profile '*' config --quiet
    @echo "compose: ok"
    {{ compose }} run --rm --no-deps --entrypoint caddy caddy fmt --diff /etc/caddy/Caddyfile >/dev/null
    {{ compose }} run --rm --no-deps -e XDG_DATA_HOME=/tmp/data -e XDG_CONFIG_HOME=/tmp/config --entrypoint caddy caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile 2>&1 | tail -n 1
    {{ compose }} build --quiet egress
    @echo "squid: ok (parsed at build time)"
    docker run --rm -v "$(pwd -W 2>/dev/null || pwd):/repo" -w /repo rhysd/actionlint:1.7.12@sha256:b1934ee5f1c509618f2508e6eb47ee0d3520686341fec936f3b79331f9315667 -color
    @echo "actionlint: ok"
