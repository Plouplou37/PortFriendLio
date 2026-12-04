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
| `data` | **yes** | api, worker, postgres | Database access. |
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
| `api` | `services/Dockerfile`, context `services/`, `BIN=api` | 8080 | `GET /api/health` → `200 {"status":"ok",…}`; `GET /api/health/ready` → `200` if the database answers, else `503` | edge, data, sandbox | 10001 |
| `worker` | `services/Dockerfile`, `BIN=worker` | 8081 | `GET /health` → `200` | data, outbound | 10001 |
| `importer` | `services/Dockerfile`, `BIN=importer` | 8090 | `GET /health` → `200` | sandbox | 10001 |
| `egress` | `infra/egress/Dockerfile` (Squid on Alpine) | 3128 | `squid -k check` | sandbox, outbound | 31 (`squid`) |
| `postgres` | `postgres:19.0-trixie` (pinned by digest) | 5432 | `pg_isready` over TCP | data | 999 (`postgres`) |
| `lgtm` *(profile `observability`)* | `grafana/otel-lgtm:0.41.2` (pinned by digest) | 3000, 4317, 4318 | image's own check | observability, edge, data, sandbox | 10001 |

**Health semantics.** `…/health` is liveness: the process is up and serving, no dependency checks, answers in well under a second. `/api/health/ready` is readiness and is the only endpoint that touches the database. Health endpoints carry no personal data and need no authentication.

**Container healthchecks.** Rust images ship no shell or curl, so Compose runs `["CMD", "/app/<bin>", "healthcheck"]`. That subcommand sends `GET http://127.0.0.1:<port><health path>` with a timeout of 2 s or less and exits `0` on a 2xx, `1` otherwise. Web uses `node -e "fetch('http://127.0.0.1:3000/healthz')…"`.

**Start order** (`depends_on … condition: service_healthy`): postgres → api → web, worker → caddy; egress → importer. The api applies database migrations before it reports healthy, which is why the worker waits for it.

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
| `db_password` | 64 hex chars (URL-safe) | postgres | Postgres only reads it when the volume is first created; see [RUNBOOK](RUNBOOK.md#rotate-a-secret). |
| `database_url` | `postgres://portfriendlio:<db_password>@postgres:5432/portfriendlio` | api, worker | Always rebuilt from `db_password`. |
| `anthropic_api_key` | The provider's key, or **empty** | importer | Empty = AI file reading disabled ([ADR-0021](adr/0021-ai-file-reading-claude-opt-in.md)). |

`just gen-secrets` creates any missing file with strong random values and never overwrites an existing one.

### Environment per service

| Service | Variables |
|---|---|
| api | `DATABASE_URL_FILE`, `APP_MASTER_KEY_FILE`, `INTERNAL_TOKEN_FILE`, `IMPORTER_URL=http://importer:8090`, `PUBLIC_ORIGIN=https://localhost:8443`, `BIND_ADDR=0.0.0.0:8080` |
| worker | `DATABASE_URL_FILE`, `APP_MASTER_KEY_FILE`, `BIND_ADDR=0.0.0.0:8081` |
| importer | `INTERNAL_TOKEN_FILE`, `ANTHROPIC_API_KEY_FILE` (file may be empty), `HTTPS_PROXY=http://egress:3128`, `BIND_ADDR=0.0.0.0:8090`. **Never** the database URL or the master key. |
| all Rust services | `RUST_LOG` (default `info`), `LOG_FORMAT=json`, `OTEL_SERVICE_NAME`, `OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf`, `OTEL_EXPORTER_OTLP_ENDPOINT` (unset unless observability is on) |
| web | `PORT=3000`, `HOSTNAME=0.0.0.0`, `API_INTERNAL_URL=http://api:8080`, `NODE_ENV=production`, `NEXT_TELEMETRY_DISABLED=1`, `OTEL_SERVICE_NAME`, `OTEL_EXPORTER_OTLP_PROTOCOL`, `OTEL_EXPORTER_OTLP_ENDPOINT` (same rule) |
| postgres | `POSTGRES_DB=portfriendlio`, `POSTGRES_USER=portfriendlio`, `POSTGRES_PASSWORD_FILE` |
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
- Protocol: OTLP over **HTTP/protobuf** on port 4318. `OTEL_SERVICE_NAME` is set per service (`web`, `api`, `worker`, `importer`).
- Grafana: `http://127.0.0.1:3001` (3000 is left to the native Next.js dev server). OTLP is also published on `127.0.0.1:4317/4318` for services running natively.
- Telemetry lives in tmpfs and is lost when lgtm restarts.
- **Local debugging tool only.** lgtm joins `edge`, `data` and `sandbox` to receive telemetry, which bridges networks that are otherwise separate. A production setup would use one collector per network, forwarding outward only.

## 8. CI commands

What [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs, so each side can reproduce it locally:

| Job | Commands |
|---|---|
| rust (in `services/`) | `cargo fmt --all --check` · `cargo clippy --workspace --all-targets --locked -- -D warnings` · `cargo test --workspace --locked` with `SQLX_OFFLINE=true` and `DATABASE_URL` pointing to a Postgres 19 service container. The toolchain (with `rustfmt` and `clippy`) comes from `services/rust-toolchain.toml`. |
| web (repo root) | Node 22, pnpm from `packageManager`: `pnpm install --frozen-lockfile` · `pnpm lint` · `pnpm typecheck` · `pnpm test` · `pnpm build` |
| e2e | `just gen-secrets` · `docker compose -f infra/compose.yaml up -d --build --wait` · `pnpm exec playwright install --with-deps chromium` · `pnpm e2e` with `BASE_URL=https://localhost:8443`; Compose logs and the Playwright report on failure. The certificate comes from Caddy's internal CA, which CI doesn't trust: Playwright runs with `ignoreHTTPSErrors`. |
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
