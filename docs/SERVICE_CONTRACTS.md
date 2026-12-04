# PortFriendLio — Service contracts

> The runtime contract every service honours: ports, health endpoints, networks, configuration, secrets, routing and container rules.
> The *why* lives in [`ARCHITECTURE.md`](ARCHITECTURE.md), [`THREAT_MODEL.md`](THREAT_MODEL.md) and the ADRs ([0002](adr/0002-services-split-by-role-docker-compose.md), [0012](adr/0012-network-segmentation-single-entry.md), [0013](adr/0013-local-first-deployment-dev-prod-parity.md), [0018](adr/0018-observability-opentelemetry.md)). The implementation is [`infra/compose.yaml`](../infra/compose.yaml). Operating it: [`RUNBOOK.md`](RUNBOOK.md).
>
> **Changing anything below means changing this file in the same pull request.**

## 1. Topology

Only Caddy publishes ports. Four of the six networks are `internal`: Docker gives them no route to the internet or to the host. Networks are drawn as hexagons; a line means "is attached to".

```mermaid
flowchart LR
  user(("Browser<br/>localhost or Tailscale"))
  internet(("Internet"))

  caddy["caddy<br/>:443 · :80"]
  web["web<br/>:3000"]
  api["api<br/>:8080"]
  worker["worker<br/>:8081"]
  migrate["migrate<br/>one-shot job"]
  importer["importer<br/>:8090<br/>untrusted files"]
  egress["egress<br/>:3128<br/>CONNECT api.anthropic.com:443 only"]
  pg[("postgres<br/>:5432")]

  ingress{{"ingress"}}
  edge{{"edge · internal"}}
  data{{"data · internal"}}
  sandbox{{"sandbox · internal"}}
  outbound{{"outbound"}}

  user -- "127.0.0.1:8443 → 443<br/>127.0.0.1:8080 → 80" --> caddy
  caddy --- ingress
  caddy --- edge
  web --- edge
  api --- edge
  api --- data
  api --- sandbox
  worker --- data
  worker --- outbound
  migrate --- data
  pg --- data
  importer --- sandbox
  egress --- sandbox
  egress --- outbound
  outbound --> internet
  ingress -. "ACME, on a server" .-> internet
```

| Network | Internal | Members | Purpose |
|---|---|---|---|
| `ingress` | no | caddy | Published ports (Docker can't publish from an internal-only container) and, on a server, ACME. |
| `edge` | **yes** | caddy, web, api | Incoming HTTP traffic. Web and api get **no internet access** from it. |
| `data` | **yes** | api, worker, migrate, postgres | Database access. |
| `sandbox` | **yes** | api, importer, egress | File-reading requests; the importer's only way out is `egress`. |
| `outbound` | no | worker, egress | The only two services that reach the internet. |
| `observability` | no | lgtm (profile only) | Publishes Grafana on 127.0.0.1. |

**Reachability, as tested against the running stack** (TCP connect; "internet" = `http://example.com`):

| from \ to | postgres | api | web | importer | egress | internet |
|---|---|---|---|---|---|---|
| caddy | ✗ | ✓ | ✓ | ✗ | ✗ | via `ingress` |
| web | ✗ | ✓ | – | ✗ | ✗ | ✗ |
| api | ✓ | – | ✓ | ✓ | ✓ | ✗ |
| worker | ✓ | ✓ | ✗ | ✗ | ✓ | ✓ |
| importer | ✗ | ✓ | ✗ | – | ✓ | ✗ (only `CONNECT api.anthropic.com:443` via egress) |
| postgres | – | ✓ | ✗ | ✗ | ✗ | ✗ |

Being on the same network is not trust: the importer can open a TCP connection to the api, so the api must authenticate every internal call (the internal token) exactly as it authenticates browsers.

## 2. Services

| Service | Image | Listens | Health | Networks | User |
|---|---|---|---|---|---|
| `caddy` | `caddy:2.11.9-alpine` (pinned by digest) | 443, 80 | `GET http://127.0.0.1:2080/healthz` (loopback-only listener) | ingress, edge | 10001 |
| `web` | `apps/web/Dockerfile`, context = repo root | 3000 | `GET /healthz` → `200 ok` | edge | 10001 |
| `api` | `services/Dockerfile`, context `services/`, `BIN=api` | 8080 | `GET /api/health` → `200 {"status":"ok",…}`; `GET /api/health/ready` → `200` if the database answers and its schema matches the build (`"schema":"current"`), else `503` | edge, data, sandbox | 10001 |
| `migrate` *(one-shot)* | the `api` image, command `migrate` (runs `/app/api migrate`) | – | none: applies the pending migrations, then exits `0` (non-zero on failure) | data | 10001 |
| `worker` | `services/Dockerfile`, `BIN=worker` | 8081 | `GET /health` → `200` | data, outbound | 10001 |
| `importer` | `services/Dockerfile`, `BIN=importer` | 8090 | `GET /health` → `200` | sandbox | 10001 |
| `egress` | `infra/egress/Dockerfile` (Squid on Alpine) | 3128 | `squid -k check` | sandbox, outbound | 31 (`squid`) |
| `postgres` | `postgres:19.0-trixie` (pinned by digest) | 5432 | `pg_isready` over TCP | data | 999 (`postgres`) |
| `lgtm` *(profile `observability`)* | `grafana/otel-lgtm:0.41.2` (pinned by digest) | 3000, 4317, 4318 | image's own check | observability, edge, data, sandbox | 10001 |

**Health semantics.** `…/health` is liveness: the process is up and serving, no dependency checks, answers in well under a second. `/api/health/ready` is readiness and is the only health endpoint that touches the database: it also compares the newest applied migration (`app_schema_version()`) with the newest one compiled into the binary and reports `schema`: `current`, `behind` (run the `migrate` job), `ahead` (a newer build migrated the database) or `unknown`. Health endpoints carry no personal data and need no authentication.

**Container healthchecks.** Rust images ship no shell or curl, so Compose runs `["CMD", "/app/<bin>", "healthcheck"]`. That subcommand sends `GET http://127.0.0.1:<port><health path>` with a timeout of 2 s or less and exits `0` on a 2xx, `1` otherwise. Web uses `node -e "fetch('http://127.0.0.1:3000/healthz')…"`.

**Start order** (`depends_on … condition: service_healthy`, and `service_completed_successfully` on `migrate`): postgres → migrate → api → web, worker → caddy; egress → importer.

- `migrate` applies the pending migrations as `pfl_migrator`, then exits. It has `restart: "no"` and no healthcheck (the image's `HEALTHCHECK` probes the api server, which the job doesn't run).
- api and worker start only after it exited `0`, so neither needs, nor holds, a role that can change the schema. They never migrate.
- A failed migration stops the start there: api and worker stay `Created`, and `docker compose up --wait` fails with `service "migrate" didn't complete successfully`.
- `up --wait` counts a job that others depend on with `service_completed_successfully` as done once it has exited `0`, so `just up` and CI wait for it like any other service.
- Every `up` runs it again; with nothing pending it is a no-op.

## 3. Configuration

Configuration is environment variables only (12-factor). Defaults live in `infra/compose.yaml`; the optional root `.env` (template: [`.env.example`](../.env.example)) overrides them when commands run through `just`.

### The `_FILE` convention for secrets

Every secret reaches a service as a file, never as a plain variable: the app reads `X` from the path in `X_FILE`.

- Compose mounts each secret read-only at `/run/secrets/<name>`, and only into the services listed below.
- Apps **trim trailing whitespace and newlines** from the file content (editors add them).
- A **required** secret that is missing or empty stops the service at startup with a clear error naming the variable, never the value.
- An **optional** secret whose file is empty means "feature disabled".
- Secret values are never logged, never put in error messages, never echoed in health output.

| Secret (`infra/secrets/<name>.txt`) | Format | Mounted into | Rotation impact |
|---|---|---|---|
| `master_key` | Base64 of 32 random bytes (44 chars) | api, worker | **Never rotate by replacement**: it unwraps every per-user data key. Losing it loses every encrypted amount ([ADR-0019](adr/0019-backups-and-master-key.md)). Back it up in a password manager. |
| `internal_token` | 64 hex chars | api, importer | Safe: replace, then restart api and importer. |
| `db_password` | 64 hex chars (URL-safe) | postgres | The bootstrap superuser, **postgres container only**. Postgres only reads it when the volume is first created; see [RUNBOOK](RUNBOOK.md#rotate-a-secret). |
| `migrator_db_password`, `api_db_password`, `worker_db_password` | 64 hex chars (URL-safe) | postgres | The roles' passwords, set when the volume is first created. Rotating one means `ALTER ROLE` too ([RUNBOOK](RUNBOOK.md#rotate-a-secret)). |
| `migrator_database_url` | `postgres://pfl_migrator:<migrator_db_password>@postgres:5432/portfriendlio` | migrate | Always rebuilt from its password. |
| `api_database_url` | `postgres://pfl_api:<api_db_password>@postgres:5432/portfriendlio` | api | Always rebuilt from its password. |
| `worker_database_url` | `postgres://pfl_worker:<worker_db_password>@postgres:5432/portfriendlio` | worker | Always rebuilt from its password. |
| `anthropic_api_key` | The provider's key, or **empty** | importer | Empty = AI file reading disabled ([ADR-0021](adr/0021-ai-file-reading-claude-opt-in.md)). |

`just gen-secrets` creates any missing file with strong random values and never overwrites an existing one. It refuses to create a role's password while that role's URL file exists: they would not match.

### Database roles

Each service connects as its own role and receives only that role's URL ([ADR-0025](adr/0025-row-level-security-three-db-roles.md)).

| Role | Used by | Attributes |
|---|---|---|
| `portfriendlio` (`POSTGRES_USER`) | the postgres container only: initialisation, healthcheck, `just psql` | Superuser. No service has its password. |
| `pfl_migrator` | migrate | `LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION BYPASSRLS CONNECTION LIMIT 5`. Owns the database `portfriendlio`, hence the `public` schema (owned by `pg_database_owner`). |
| `pfl_api` | api | `LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS CONNECTION LIMIT 30`. Owns nothing. |
| `pfl_worker` | worker | Same as `pfl_api`. |

[`infra/postgres/initdb/10-app-roles.sh`](../infra/postgres/initdb/10-app-roles.sh) creates the three roles and hands the database to `pfl_migrator`, **only when the volume is first initialised** (the image runs `/docker-entrypoint-initdb.d/` on an empty data directory only). `CONNECT` on the database, table privileges and row-level security are the migrations' job, not the script's.

### Environment per service

| Service | Variables |
|---|---|
| api | `DATABASE_URL_FILE=/run/secrets/api_database_url`, `APP_MASTER_KEY_FILE`, `INTERNAL_TOKEN_FILE`, `IMPORTER_URL=http://importer:8090`, `PUBLIC_ORIGIN=https://localhost:8443`, `BIND_ADDR=0.0.0.0:8080` |
| migrate | `DATABASE_URL_FILE=/run/secrets/migrator_database_url`. **Never** the master key or the internal token. |
| worker | `DATABASE_URL_FILE=/run/secrets/worker_database_url`, `APP_MASTER_KEY_FILE`, `BIND_ADDR=0.0.0.0:8081` |
| importer | `INTERNAL_TOKEN_FILE`, `ANTHROPIC_API_KEY_FILE` (file may be empty), `HTTPS_PROXY=http://egress:3128`, `BIND_ADDR=0.0.0.0:8090`. **Never** the database URL or the master key. |
| all Rust services | `RUST_LOG` (default `info`), `LOG_FORMAT=json`, `OTEL_SERVICE_NAME`, `OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf`, `OTEL_EXPORTER_OTLP_ENDPOINT` (unset unless observability is on) |
| web | `PORT=3000`, `HOSTNAME=0.0.0.0`, `API_INTERNAL_URL=http://api:8080`, `NODE_ENV=production`, `NEXT_TELEMETRY_DISABLED=1`, `OTEL_SERVICE_NAME`, `OTEL_EXPORTER_OTLP_PROTOCOL`, `OTEL_EXPORTER_OTLP_ENDPOINT` (same rule) |
| postgres | `POSTGRES_DB=portfriendlio`, `POSTGRES_USER=portfriendlio`, `POSTGRES_PASSWORD_FILE`; for the init script: `PFL_MIGRATOR_PASSWORD_FILE`, `PFL_API_PASSWORD_FILE`, `PFL_WORKER_PASSWORD_FILE` (`/run/secrets/<role>_db_password`) |
| caddy | `PFL_SITE_ADDRESS` (default `localhost`), `PFL_HTTPS_PORT` (default `8443`, used in the HTTP→HTTPS redirect) |

`PUBLIC_ORIGIN` is the origin the browser sees. The api uses it for the CSRF Origin check, cookie scope and the passkey relying-party id, so it changes when testing over Tailscale.

### Host settings (`.env`)

Read by Compose when it builds the configuration, not by the apps. Every one is optional.

| Variable | Default | Effect |
|---|---|---|
| `PFL_BIND_IP` | `127.0.0.1` | Host interface Caddy's ports are published on. Loopback on a laptop (Tailscale also connects through it); `0.0.0.0` only on a server behind a firewall. |
| `PFL_HTTPS_PORT`, `PFL_HTTP_PORT` | `8443`, `8080` | Published host ports for Caddy's 443 and 80. |
| `PFL_SITE_ADDRESS` | `localhost` | The site names Caddy serves (and certifies). |
| `PUBLIC_ORIGIN` | `https://localhost:8443` | Passed to the api (above). |
| `PFL_GRAFANA_PORT` | `3001` | Grafana on `127.0.0.1` (observability profile). |
| `PFL_DB_PORT` | `5432` | Postgres on `127.0.0.1`, only with `infra/compose.dev.yaml` (`just dev-db`). |
| `PFL_TEST_DB_PORT` | `55439` | The throwaway test database (`postgres-test`, profile `test`) on `127.0.0.1`, only with `infra/compose.dev.yaml` (`just test-db`). |
| `PFL_IMAGE_TAG` | `local` | Tag of the locally built images. |
| `RUST_LOG`, `OTEL_EXPORTER_OTLP_ENDPOINT` | `info`, unset | Passed to the services (above). |

## 4. Routing and headers (Caddy)

Source: [`infra/caddy/Caddyfile`](../infra/caddy/Caddyfile).

| Request | Goes to |
|---|---|
| `https://localhost:8443/api` and `/api/*`, including the WebSocket `/api/ws` | `api:8080`, **path unchanged** |
| any other `https://…` path | `web:3000` |
| `http://<host>:8080/<path>` | `308` → `https://<host>:8443/<path>` |

- **TLS**: `tls internal` (Caddy's local CA, kept in the `caddy_data` volume). HTTP/1.1 and HTTP/2; no HTTP/3 (no UDP port published).
- **Every response**: `Strict-Transport-Security: max-age=31536000; includeSubDomains`, `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: same-origin` (no `Referer` is ever sent to another site, [THREAT_MODEL §6](THREAT_MODEL.md#6-baseline-controls)), `Permissions-Policy: camera=(), microphone=(), geolocation=()`. `Server`, `X-Powered-By` and `Via` are removed. Caddy's values override an upstream's.
- **`/api/*` responses**: `Content-Security-Policy: default-src 'none'; frame-ancestors 'none'`.
- **HTML CSP**: set by the Next.js middleware with a per-request nonce, **not** by Caddy.
- **Body size limits**: 10 MB on `/api/*` (uploads), 1 MB elsewhere → `413`.
- **Compression**: zstd/gzip on web responses only. API responses are not compressed (BREACH: they can carry CSRF tokens next to user input).
- **Timeouts**: 10 s to read headers, 60 s to read a body, 2 min idle; no write timeout (it would cut WebSockets).
- **Access logs**: JSON on stdout. Client IPs truncated (/16 IPv4, /32 IPv6), query strings replaced by `?[REDACTED]` (magic-link tokens), `Referer` and `X-Forwarded-For` dropped, `Cookie`/`Authorization`/`Set-Cookie` redacted.
- **No admin API** (`admin off`).
- **Not yet**: per-IP rate limiting needs a custom Caddy build with a plugin. Until then the api rate-limits per user and per IP itself.

## 5. Container rules

Every container, enforced by `x-hardened` in `infra/compose.yaml` and verified on the running stack (`CapEff` = 0 everywhere):

| Rule | How |
|---|---|
| Non-root | App containers run as **uid:gid 10001:10001**, whatever the image's `USER`. Images must not depend on a specific uid: files world-readable, binaries world-executable, no writes outside `/tmp`. |
| Read-only root filesystem | `read_only: true`. The only writable path is `/tmp` (tmpfs, 64 MB, `noexec,nosuid,nodev`). Postgres and lgtm get their own data mounts. |
| No capabilities | `cap_drop: [ALL]`, nothing added back, including for Caddy (Docker sets `net.ipv4.ip_unprivileged_port_start=0`, so binding 80/443 needs no capability) and Postgres (started directly as `postgres`, so the entrypoint never needs `gosu`). |
| No privilege escalation | `security_opt: no-new-privileges:true`. |
| Limits | Memory, CPU and PID limits on every service (`deploy.resources.limits`). |
| Signals | `init: true` on app containers (a tiny init as PID 1). Apps stop gracefully on `SIGTERM` within `stop_grace_period` (20 s for api and worker). |
| Logs | JSON, one event per line, on stdout/stderr. Docker rotates them (`json-file`, 3 × 10 MB). No amounts or personal data ([ADR-0018](adr/0018-observability-opentelemetry.md)). |
| Images | Third-party images pinned by version **and** digest. Locally built images use `pull_policy: build`, so they are never pulled from a registry. |
| Rust binaries | At `/app/<bin>`, with a `healthcheck` subcommand (§2). |

## 6. Egress proxy

Source: [`infra/egress/squid.conf`](../infra/egress/squid.conf).

- Allows exactly one thing: `CONNECT api.anthropic.com:443`. Plain HTTP requests, other ports, other domains and IP literals get `403`.
- The allowlist uses `dstdomain -n`: no reverse-DNS lookup, so an attacker can't make their own IP "look like" an allowed name through its PTR record. Squid resolves the name itself; the importer never chooses the destination IP.
- Only private-range clients are accepted; nothing is cached; the Squid version is hidden from error pages.
- Each request is logged to stdout, one line each: `client=… method=CONNECT target=api.anthropic.com:443 status=200 result=TCP_TUNNEL`, and denials show `status=403 result=TCP_DENIED`.
- Residual risk: the TLS inside the tunnel isn't inspected, so the SNI isn't checked against the CONNECT host. A compromised importer can only reach the IP addresses `api.anthropic.com` resolves to.

## 7. Observability

- Off by default. `just up-obs` starts the `observability` profile (`grafana/otel-lgtm`: OTel collector, Grafana, Loki, Tempo, Prometheus) and sets `OTEL_EXPORTER_OTLP_ENDPOINT=http://lgtm:4318` for every service.
- When `OTEL_EXPORTER_OTLP_ENDPOINT` is unset, services export nothing and must not log errors about it.
- Protocol: OTLP over **HTTP/protobuf** on port 4318. `OTEL_SERVICE_NAME` is set per service (`web`, `api`, `migrate`, `worker`, `importer`).
- Grafana: `http://127.0.0.1:3001` (3000 is left to the native Next.js dev server). OTLP is also published on `127.0.0.1:4317/4318` for services running natively.
- Telemetry lives in tmpfs and is lost when lgtm restarts.
- **Local debugging tool only.** lgtm joins `edge`, `data` and `sandbox` to receive telemetry, which bridges networks that are otherwise separate. A production setup would use one collector per network, forwarding outward only.

## 8. CI commands

What [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs, so each side can reproduce it locally:

| Job | Commands |
|---|---|
| rust (in `services/`) | `cargo fmt --all --check` · `cargo clippy --workspace --all-targets --locked -- -D warnings` · `cargo test --workspace --locked` with `SQLX_OFFLINE=true` and `DATABASE_URL` pointing to a Postgres 19 service container (a superuser: the tests create the three roles with a fixed test password, then migrate each test database as `pfl_migrator` and query as `pfl_api`/`pfl_worker`, see §10). The toolchain (with `rustfmt` and `clippy`) comes from `services/rust-toolchain.toml`. |
| web (repo root) | Node 22, pnpm from `packageManager`: `pnpm install --frozen-lockfile` · `pnpm lint` · `pnpm typecheck` · `pnpm test` · `pnpm build` |
| e2e | `just gen-secrets` · `docker compose -f infra/compose.yaml up -d --build --wait` (the `migrate` job included; the status page test then proves the api reaches Postgres as `pfl_api` with a current schema) · `pnpm exec playwright install --with-deps chromium` · `pnpm e2e` with `BASE_URL=https://localhost:8443`; Compose logs and the Playwright report on failure. The certificate comes from Caddy's internal CA, which CI doesn't trust: Playwright runs with `ignoreHTTPSErrors`. |
| security | gitleaks (full history) · `cargo deny check` (`services/deny.toml`) · `pnpm audit --prod --audit-level high` |
| infra | `just check-infra`: Compose config, `caddy fmt`/`caddy validate`, Squid parse, actionlint |
| CodeQL ([`codeql.yml`](../.github/workflows/codeql.yml)) | `actions`, `javascript-typescript`, `rust`, `security-extended` queries |

## 9. Versions

| Component | Version |
|---|---|
| PostgreSQL | 19 (Compose, CI service container and backend tests use the same major) |
| Node.js | 22 LTS |
| pnpm | 10, from `packageManager` |
| Caddy | 2.11 |
| Squid | 7 (Alpine 3.24 package) |
| Rust | from `services/rust-toolchain.toml` |

## 10. API conventions: sessions, authorization, row-level security

The request and response shapes are the generated OpenAPI document ([`packages/api-client/openapi.json`](../packages/api-client/openapi.json), refreshed by `just openapi`, checked by CI): never restate them here ([ADR-0027](adr/0027-contract-first-api.md)). This section states the rules every route follows. Code: `services/crates/api/src/{session,origin,policy,error}.rs` and `services/crates/db/src/rls.rs`.

### Errors

Every error is `{"error":"<code>"}` with a stable code (`ErrorCode` in the document), and nothing else: no input, no internals.

| Status | Codes |
|---|---|
| 400 | `invalid_request` (malformed JSON, unknown field, broken rule) · `invalid_token` (one-time link unknown, expired, revoked or used: one answer for all) · `invalid_code` (TOTP or recovery code) · `invalid_credential` (WebAuthn) |
| 401 | `unauthenticated`: no session of the kind the route needs |
| 403 | `reauthentication_required` (step-up older than 10 min) · `bad_origin` (CSRF check) · `forbidden` (a member lacking the circle role) |
| 404 | `not_found`: unknown **or not visible to the caller**, including a malformed id |
| 405, 409, 415, 429 | `method_not_allowed` · `conflict`, `last_admin` · `unsupported_media_type` · `rate_limited` |
| 500, 501 | `internal` (logged server-side) · `not_implemented` (in the contract, not built yet) |

### Sessions ([ADR-0024](adr/0024-server-side-sessions-step-up-reauth.md))

- **Cookie**: `__Host-pfl_session=<43 base64url chars>; HttpOnly; SameSite=Strict; Secure; Path=/; Max-Age=<lifetime>`. The token is 256 random bits; only its SHA-256 is stored (`sessions.token_hash`).
- **Stages and lifetimes**: `second_factor` (after a magic link, 10 min), `enrollment` (a new account registering its first factor, 30 min), `active` (30 days absolute, 7 days idle). The database caps them too (`CHECK` constraints) and `auth_resolve_session` enforces the idle limit.
- **A session never changes stage.** Each step up (second factor accepted, enrollment finished, sign-in) creates a new session with `session::create(tx, user, stage, user_agent)` and deletes the previous one in the same transaction, then returns its `Set-Cookie`.
- **Policy is declared by the first extractor of the handler**; no extractor means public:

  | Extractor | Accepts | Otherwise |
  |---|---|---|
  | `CurrentUser` | an `active` session | `401 unauthenticated` |
  | `RecentAuth` | `active`, re-authenticated within 10 min | `401`, or `403 reauthentication_required` |
  | `SecondFactorSession` | `second_factor` | `401` |
  | `SignInOrStepUp` | `second_factor` or `active` | `401` |
  | `EnrollmentOrRecentAuth` | `enrollment`, or what `RecentAuth` accepts | `401`, or `403` |
  | `MaybeSession` | anything (public routes that adapt to a signed-in caller) | – |

- **Step-up** (`RecentAuth`): adding a passkey or an authenticator app, regenerating recovery codes, deleting the account, and any later action that would let a thief keep access. A successful TOTP check or passkey sign-in on an active session refreshes `authenticated_at`.
- A `401` for a cookie that matches no live session also deletes the cookie (`Max-Age=0`); a live session of another stage is never cleared.
- Ending sessions: `POST /api/auth/logout` (idempotent, always 204), `DELETE /api/sessions/{id}`, `POST /api/sessions/revoke-all` (every session but the current one).

### CSRF

Besides `SameSite=Strict`, every request other than `GET` and `HEAD` must carry `Origin` equal to `PUBLIC_ORIGIN` (default port dropped, compared case-insensitively), or the api answers `403 bad_origin` before routing. A missing `Origin` is refused too.

### Tokens never travel in URL paths

Paths end up in proxy and server logs; Caddy redacts query strings (§4). Links put tokens in the **query string** (`/{locale}/auth/enroll?token=…`, `/{locale}/invite?token=…`), and the api takes them in **JSON bodies** (`POST /api/auth/enroll`, `POST /api/invites/preview`, `POST /api/invites/join-requests`), never as path segments.

### Authorization ([ADR-0020](adr/0020-threat-model-and-authorization.md))

- Circle-scoped handlers call `policy::require_member(tx, circle)` or `policy::require_admin(tx, circle)` inside the transaction acting for the caller: outsiders get `404 not_found`, members lacking the role `403 forbidden`.
- `services/crates/api/tests/authorization_matrix.rs` lists **every documented route × anonymous, non-member, member, admin** with the expected status written out. A route missing from it fails the build. Routes not built yet are `Pending`: their target statuses are already written, the test checks `401` from their extractor and `501` elsewhere, and fails as soon as a pending route answers something else until its row is switched to `Implemented`.

### Row-level security ([ADR-0025](adr/0025-row-level-security-three-db-roles.md))

- **Every query on behalf of a user** runs in a transaction acting for that user:
  ```rust
  let row = pfl_db::rls::with_user(&state.db, user.user_id, |tx| Box::pin(async move {
      sqlx::query!("SELECT … FROM circles WHERE id = $1", circle).fetch_optional(&mut *tx).await
  })).await?;
  ```
  `with_user` runs `set_config('app.user_id', $1, true)` (transaction-local) then commits on `Ok`, rolls back on `Err`. `begin_as(pool, user)` gives the transaction itself; `act_as(tx, user)` switches an open one. Without it every table looks empty: safe, but surely a bug. Queries still scope by the caller explicitly (`WHERE user_id = $1`): RLS is the second net.
- **Policies** key on `app_current_user_id()` (NULL when unset) and, for circles, on `app_circle_role(circle_id)` (`'admin'`, `'member'` or NULL). A new table needs, in its migration: `ENABLE` and `FORCE ROW LEVEL SECURITY`; one policy per command, without a `TO` clause; explicit `GRANT`s per role (column lists for `UPDATE`); a row in `TABLES` in `services/crates/db/tests/rls.rs` (the catalogue test fails otherwise) and tests run as `pfl_api`. A policy must not query its own table (recursion): use a `SECURITY DEFINER` helper.
- `INSERT … RETURNING` must also pass the table's `SELECT` policy: when the creator can't see the new row yet (a circle before its first member), generate the id in Rust and insert without `RETURNING`.
- **Before sign-in**, the only openings are narrow `SECURITY DEFINER` functions owned by `pfl_migrator`. Template:
  ```sql
  CREATE FUNCTION auth_something(p_token_hash bytea) RETURNS uuid
      LANGUAGE sql VOLATILE SECURITY DEFINER
      SET search_path = pg_catalog, public, pg_temp
  AS $$ … every name schema-qualified (public.table), only the columns needed … $$;
  GRANT EXECUTE ON FUNCTION auth_something(bytea) TO pfl_api;
  ```
  PUBLIC gets no `EXECUTE` (default privileges). Each one takes a secret (a token hash) or acts only for `app_current_user_id()`, and is listed with its grantee in `services/crates/db/tests/definer_functions.rs`, which fails for an unlisted one. Today: `auth_resolve_session`, `auth_find_user_by_email`, `auth_consume_enrollment_token`, `auth_consume_magic_link`, `auth_take_webauthn_challenge`, `auth_passkeys_for_user`, `invite_preview`, `invite_request_to_join`, `auth_verify_join_request`, `join_request_admin_recipients`, `admin_account_count` (api); `auth_purge_expired` (worker); `app_schema_version`, `app_circle_role`, `app_shares_circle_with`, `app_can_found_circle` (both).
- **Tests** use `#[sqlx::test(migrations = false)]` and `pfl_db::testing::TestDb::new(pool)`: it creates the three roles, migrates as `pfl_migrator` and hands out pools for `pfl_api` and `pfl_worker` (plus the superuser pool, for fixtures only). They need a throwaway cluster (`just test-db`), never the stack's database.

### Outbox jobs ([ADR-0011](adr/0011-transactional-outbox-postgres-queue.md))

- The api can only append (`INSERT`); the worker can only read and update. A job acting for one user carries `"user_id"` in its payload; its handler reads it with `Job::acting_user()` and runs every query through `with_user`. Work about many users goes through a narrow definer function granted to `pfl_worker`, or is split into one job per user.
- `NewJob::scrub_keys` lists payload keys the worker deletes once the job is done or dead-lettered: personal data and one-time links never outlive their job.
- **Email**: topic `email.send`, enqueued with `pfl_db::outbox::email::enqueue(tx, idempotency_key, &EmailJob, trace)` in the same transaction as the change. Payload `{"template", "to", "locale", "params"}`; templates `magic_link {link, expires_in_minutes, circle_name}`, `enrollment {link, expires_in_hours}`, `join_request_received {circle_name, requester_display_name, link}` (to each admin), `join_request_approved {circle_name, link}`. `to` and `params` are scrubbed. The worker side is `pfl_worker::email::{EmailSender, register}`; the SMTP sender reads `SMTP_URL_FILE` (secret `smtp://user:password@host:port`; an empty file disables email) and `MAIL_FROM`, both to be added to the worker's configuration with it.

