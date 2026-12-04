# PortFriendLio — Runbook

> How to set up, run, test and repair the stack on a developer machine.
> What each service exposes (ports, networks, secrets, headers) is the contract in [`SERVICE_CONTRACTS.md`](SERVICE_CONTRACTS.md); why it is built that way is in [`ARCHITECTURE.md`](ARCHITECTURE.md) and the [ADRs](adr/).

**At a glance**

| What | Where |
|---|---|
| The app | `https://localhost:8443` |
| Plain HTTP | `http://localhost:8080` → `308` to HTTPS |
| Grafana *(observability profile)* | `http://127.0.0.1:3001` |
| Postgres *(only with `just dev-db`)* | `127.0.0.1:5432`, database `portfriendlio`; a native api connects as `pfl_api` ([§3](#native-development)) |
| Test database *(only with `just test-db`)* | `postgres://pfl_test:pfl-test-only@127.0.0.1:55439/pfl_test` (throwaway, in memory) |

Everything is published on `127.0.0.1` only: nothing is reachable from your network unless you set it up on purpose ([phone testing](#5-test-on-a-phone-over-tailscale)).

> **One-time upgrade: reset the local database.** The stack now connects to Postgres through three roles (`pfl_migrator`, `pfl_api`, `pfl_worker`, [§3](#database-roles-and-migrations)). Postgres creates them **only when its volume is first initialised**, so a database volume created before this change has none of them: `just up` stops at the migrate job (`password authentication failed for user "pfl_migrator"`) and the api and the worker never start. Reset it once:
>
> ```bash
> just nuke     # deletes the database and Caddy's local CA (trust the new CA afterwards, §2)
> just up
> ```
>
> `just gen-secrets` (run by `just up`) adds the new secret files. The old `infra/secrets/database_url.txt` is no longer used: delete it.

## 1. Prerequisites

| Tool | Version | Needed for |
|---|---|---|
| Docker Engine with the Compose v2 plugin (`docker compose`) | Engine 25 or later (healthcheck `start_interval`); any current Docker Desktop | Everything |
| [just](https://github.com/casey/just) | 1.44 or later (recipe groups, `[script]`) | Every command below |
| Bash | Git Bash on Windows (ships with Git for Windows) | `just` runs its recipes in bash |
| rustup | The toolchain is pinned in `services/rust-toolchain.toml` | Native Rust development and tests |
| sqlx-cli | Same minor version as the `sqlx` crate (`cargo install sqlx-cli --locked`) | `just sqlx-prepare` only |
| Node.js + pnpm | Node 22 LTS; pnpm from `packageManager` (`corepack enable`) | Native web development, end-to-end tests |
| Tailscale | Any | Optional: testing on a phone |

**Windows:** start `just` from **Git Bash**, not PowerShell or cmd. In PowerShell, `bash` may resolve to WSL, which can't see your Windows Docker paths the same way.

## 2. First-time setup

1. **Clone outside OneDrive** (or Dropbox, iCloud Drive…), for example under `C:\dev\`. A synced folder would upload `infra/secrets/` to the cloud, and the sync client locks files that Docker mounts.
2. **Create the secrets:**
   ```bash
   just gen-secrets
   ```
   This writes `infra/secrets/*.txt` (git-ignored) and never overwrites an existing file. See [`infra/secrets/README.md`](../infra/secrets/README.md) for what each one is.
3. **Back up `infra/secrets/master_key.txt` in your password manager, now.** Without it every encrypted amount is lost, backups included ([ADR-0019](adr/0019-backups-and-master-key.md)).
4. *(Optional)* `cp .env.example .env` and adjust ports or names. Every value has a default.
5. **Start the stack:**
   ```bash
   just up
   ```
   It builds the images, applies the database migrations, starts every service and waits until all of them report healthy. The first build takes several minutes.
6. **Trust Caddy's local certificate authority, once** (see below), then open `https://localhost:8443`.
7. **Create your account** with `just founder` ([below](#create-the-founder-account)).

### Trust the local certificate authority

Caddy issues the HTTPS certificate for `localhost` from its own local CA, created the first time it starts and kept in the `caddy_data` volume. Until your system trusts that CA the browser shows a warning, and it also refuses service workers and passkeys on the page, so the app can't be tested properly.

```bash
just ca-cert          # writes ./caddy-local-root.crt (git-ignored)
```

| System | Trust it | Remove the trust later |
|---|---|---|
| **Windows** (Chrome, Edge) | `certutil -user -addstore Root caddy-local-root.crt`, then accept the dialog | `certutil -user -delstore Root "Caddy Local Authority - <year> ECC Root"` |
| **macOS** (Safari, Chrome) | `security add-trusted-cert -r trustRoot -k ~/Library/Keychains/login.keychain-db caddy-local-root.crt` | `security delete-certificate -c "Caddy Local Authority - <year> ECC Root" ~/Library/Keychains/login.keychain-db` |
| **Linux** (system) | `sudo cp caddy-local-root.crt /usr/local/share/ca-certificates/portfriendlio-caddy-root.crt && sudo update-ca-certificates` | `sudo rm /usr/local/share/ca-certificates/portfriendlio-caddy-root.crt && sudo update-ca-certificates --fresh` |
| **Linux** (Chrome, Chromium: NSS, package `libnss3-tools`) | `certutil -d sql:$HOME/.pki/nssdb -A -t "C,," -n "PortFriendLio local CA" -i caddy-local-root.crt` | `certutil -d sql:$HOME/.pki/nssdb -D -n "PortFriendLio local CA"` |
| **Firefox** (any system) | Settings → Privacy & Security → Certificates → View Certificates → Authorities → Import, tick "Trust this CA to identify websites" | Same dialog → select it → Delete or Distrust |

The exact name (`Caddy Local Authority - <year> ECC Root`) is printed by `openssl x509 -in caddy-local-root.crt -noout -subject`. Restart the browser, open `https://localhost:8443`, then delete `caddy-local-root.crt`.

> **Warning.** This root can sign a certificate for **any** domain, not only `localhost`, and its private key sits in the `caddy_data` volume. Whoever can read that volume could impersonate any website to your browser. Trust it only on your own machine, and remove the trust when you stop working on PortFriendLio, or before `just nuke` (which creates a new root).

### Create the founder account

The first account is created from the command line, never from a public sign-up page:

```bash
just founder email=you@example.test name="Alex"            # locale defaults to fr
just founder you@example.test "Alex" en                    # the same, by position
```

It runs `api admin create-founder` in a one-off container (`docker compose run`, which starts Postgres and the migrate job first if needed) and prints a **one-time enrollment link** on stdout:

- valid **24 hours**, for a **single use**: open it in the browser where you will sign in, and treat it like a password until then;
- running the command again before you have enrolled issues a fresh link and invalidates the previous one;
- once the founder has enrolled, the command refuses to run.

## 3. Daily commands

Run `just` for the full list.

| Command | What it does |
|---|---|
| `just up` | Build what changed, apply pending migrations, start everything, wait until healthy |
| `just ps` | Containers and their health, and the exit code of the migrate job |
| `just migrate` | Apply pending migrations only (the one-shot `migrate` job), e.g. after pulling |
| `just founder email=… name=…` | Create the founder account and print its enrollment link ([§2](#create-the-founder-account)) |
| `just logs [service…]` | Follow the logs, e.g. `just logs api worker` |
| `just down` | Stop and remove the containers; the database and the local CA are kept |
| `just psql` | `psql` inside the database container (also reads SQL from a pipe: `echo 'select 1' \| just psql`) |
| `just test` · `just lint` · `just fmt` | Rust and web tests, linters, formatters, as in CI |
| `just e2e` | Full stack + Playwright (expects the API and database healthy) |
| `just openapi` | Refresh `packages/api-client` from the API's OpenAPI spec after changing an API route; CI fails if you forget |
| `just check-infra` | Validate Compose, the Caddyfile, the Squid config and the GitHub workflows |
| `just up-obs` | `just up` plus Grafana and telemetry ([§4](#4-observability)) |
| `just dev-db` | Only Postgres, published on `127.0.0.1` for native development |
| `just test-db` · `just sqlx-prepare` | Throwaway test database; refresh the sqlx query cache ([below](#tests-and-the-sqlx-cache)) |
| `just ca-cert` | Export Caddy's local root certificate |
| `just nuke` | Delete containers **and volumes** (database, local CA); asks first |

**Raw Compose commands** (`docker compose -f infra/compose.yaml …`) don't read the root `.env`; add `--env-file .env` when you have one. That matters for `up`: without it, containers are recreated with the default ports and origin. `restart`, `exec` and `logs` don't care.

### Database roles and migrations

Each service reaches Postgres as its own role, with its own password file ([ADR-0025](adr/0025-row-level-security-three-db-roles.md)). `pfl_migrator` owns the database and the schema, and only the one-shot `migrate` job uses it. `pfl_api` and `pfl_worker` own nothing and have `NOBYPASSRLS`: the processes that serve requests and run background jobs can neither change the schema nor bypass row-level security. The bootstrap superuser `portfriendlio` never leaves the Postgres container (`just psql` uses it from inside). [`infra/postgres/initdb/10-app-roles.sh`](../infra/postgres/initdb/10-app-roles.sh) creates the roles **when the database volume is first initialised, and only then**; privileges and row-level security policies come with the migrations.

Start order: postgres → **migrate** → api → web, worker → caddy; egress → importer. `just up` runs the migrate job every time (with nothing pending it does nothing) and starts the api and the worker only once it has exited `0`. `just migrate` runs it alone; like every Compose command here it rebuilds the image first, so it applies the migrations of the code you have checked out.

### Native development

`just dev-db` starts only the stack's Postgres and publishes it on `127.0.0.1:${PFL_DB_PORT:-5432}`, for `cargo run` on the host. A native api connects as `pfl_api`, like the container:

```bash
just dev-db
export DATABASE_URL="postgres://pfl_api:$(cat infra/secrets/api_db_password.txt)@localhost:5432/portfriendlio"
```

The api doesn't migrate: the schema comes from the migrate job. It is already there if you ran `just up` since the last migration was added (same `pgdata` volume). Otherwise run `just migrate`, then `just dev-db` again: Compose commands without the dev override (`just up`, `just migrate`, `just founder`) recreate the Postgres container without its published port. The data stays.

### Tests and the sqlx cache

Tests never run against the stack's database (its roles have real passwords), but against a throwaway Postgres in memory:

```bash
just test-db         # start it on 127.0.0.1:${PFL_TEST_DB_PORT:-55439} and print its URL
just test-rust       # start it if needed, then cargo test against it
just sqlx-prepare    # after changing a query or a migration: refresh services/.sqlx, then commit it
```

- Its credentials are fixed and published: `postgres://pfl_test:pfl-test-only@127.0.0.1:55439/pfl_test`. It listens on loopback only and holds nothing real. The Rust test helpers create `pfl_migrator`, `pfl_api` and `pfl_worker` there themselves.
- Its data lives in a tmpfs: `just down` wipes it, and the next `just test-db` starts from an empty cluster.
- `just sqlx-prepare` creates the three roles (`services/crates/db/src/testing/roles.sql`), applies the migrations with `sqlx migrate run`, then runs `cargo sqlx prepare`. CI and the image builds compile against the committed `.sqlx/` (`SQLX_OFFLINE=true`), with no database.
- An exported `DATABASE_URL` (or one in `.env`) overrides the test URL in `just test-rust`. Point it only at a throwaway database.

The native Next.js dev server listens on port 3000: open it as `http://127.0.0.1:3000`, not `localhost` ([why](#a-localhost-page-is-forced-to-https)).

## 4. Observability

```bash
just up-obs
```

It starts the `observability` profile (`grafana/otel-lgtm`: an OpenTelemetry collector, Grafana, Loki, Tempo and Prometheus) and points every service at it (`OTEL_EXPORTER_OTLP_ENDPOINT=http://lgtm:4318`), for this run only.

- **Grafana**: `http://127.0.0.1:3001`. It opens **without a login** (the image enables anonymous admin access), which is why it is published on `127.0.0.1` only. Never publish it anywhere else.
- **Services running natively** export to `http://127.0.0.1:4318` (OTLP over HTTP) or `127.0.0.1:4317` (gRPC).
- Telemetry lives in memory and is lost when `lgtm` restarts.
- **Turn it off** with `just down`, then `just up`. A plain `just up` would turn export off but leave `lgtm` running.

This profile bridges the otherwise separate networks to collect telemetry: it is a local debugging tool, never a production setup ([SERVICE_CONTRACTS §7](SERVICE_CONTRACTS.md#7-observability)).

## 5. Test on a phone over Tailscale

Passkeys, push notifications and installing the app need real HTTPS on a real name. Tailscale gives the phone a private, encrypted path to your computer with a real certificate, without opening anything to the internet ([ADR-0013](adr/0013-local-first-deployment-dev-prod-parity.md)).

1. Install Tailscale on the computer and the phone, signed in to the same tailnet. In the admin console, enable **MagicDNS** and **HTTPS certificates**. Your computer's name is `<host>.<tailnet>.ts.net` (`tailscale status` shows it).
2. In `.env`:
   ```bash
   PFL_SITE_ADDRESS="localhost, <host>.<tailnet>.ts.net"
   PUBLIC_ORIGIN=https://<host>.<tailnet>.ts.net
   ```
   Caddy then also answers to that name, and the api accepts it as the origin for CSRF checks, cookies and passkeys.
3. `just up` (recreates Caddy and the api with the new settings).
4. Put Tailscale in front of Caddy:
   ```bash
   tailscale serve --bg https+insecure://localhost:8443
   ```
   Tailscale terminates HTTPS on port 443 with a real certificate for `<host>.<tailnet>.ts.net` and forwards to Caddy over loopback. `https+insecure` only means Tailscale doesn't check Caddy's local certificate on that loopback hop.
5. On the phone, open `https://<host>.<tailnet>.ts.net`. Nothing to install or trust on the phone.
6. When done: `tailscale serve --https=443 off`, and put `.env` back.

**Never use `tailscale funnel`**: it publishes the service to the whole internet. Keep `PFL_BIND_IP=127.0.0.1`: `tailscale serve` connects through loopback, so the stack never needs to listen on another interface. The computer must stay awake while the phone uses it.

## 6. Reset, rotate and recover

### Restart or rebuild

```bash
docker compose -f infra/compose.yaml restart api         # restart one service
just up                                                  # rebuild what changed and apply config changes
```

### Start again from zero

```bash
just nuke     # deletes containers and volumes: the database and Caddy's local CA. Secrets are kept.
just up
```

Then trust the new local CA ([§2](#trust-the-local-certificate-authority)), after removing the old one.

### Rotate a secret

The secrets are files in `infra/secrets/`; `just gen-secrets` recreates only the missing ones. A running container picks up a replaced file when it restarts.

| Secret | How |
|---|---|
| `internal_token` | Safe at any time: `rm infra/secrets/internal_token.txt && just gen-secrets`, then `docker compose -f infra/compose.yaml restart api importer`. |
| `migrator_db_password`, `api_db_password`, `worker_db_password` (keep the data) | Postgres reads them only when its volume is first created, so the role's password must be changed too, then the URL file rebuilt and the service restarted. See below. |
| `db_password` (keep the data) | Same procedure for the bootstrap superuser `portfriendlio`. No service connects with it: nothing to restart. |
| Any database password (throw the data away) | `just nuke`, delete the password file and its `_database_url.txt` if it has one, `just up`. |
| `anthropic_api_key` | Write the key without echoing it or leaving it in your shell history, then restart the importer (below). Empty the file (`: > infra/secrets/anthropic_api_key.txt`) to turn AI file reading off. |
| `master_key` | **Never replace it.** It unwraps every per-user data key: a new one makes every encrypted amount unreadable. Rotating it means re-wrapping every data key under a new master key ([ADR-0007](adr/0007-app-level-envelope-encryption.md)); that procedure isn't built yet. If the key leaks, treat it as an incident. If it is lost with no copy, the encrypted amounts are gone for good. |

**A role's password, keeping the data** (stack running). Here `pfl_api`; for the others replace `api` with `worker` or `migrator`:

```bash
rm infra/secrets/api_db_password.txt infra/secrets/api_database_url.txt
just gen-secrets                 # a new password, and the URL rebuilt from it
# Set it on the role. It goes through stdin, never on a command line; the SET keeps
# the statement, password included, out of the server log if it fails.
printf "SET log_min_error_statement = panic;\nALTER ROLE pfl_api PASSWORD '%s';\n" \
    "$(cat infra/secrets/api_db_password.txt)" \
  | docker compose -f infra/compose.yaml exec -T postgres \
      psql -v ON_ERROR_STOP=1 --quiet --username=portfriendlio --dbname=portfriendlio
docker compose -f infra/compose.yaml restart api
```

Restart the service that uses the role: `api` or `worker`. Open connections keep working until it restarts with the new URL. For `pfl_migrator` there is nothing to restart: the next `just migrate` or `just up` uses the new URL.

**`db_password`, keeping the data:** the same, with `infra/secrets/db_password.txt` alone (it has no URL file) and `ALTER ROLE portfriendlio`, and no restart.

**`anthropic_api_key`:**

```bash
read -rs -p "Anthropic API key: " key && printf '%s' "$key" > infra/secrets/anthropic_api_key.txt; unset key; echo
docker compose -f infra/compose.yaml restart importer
```

### Backups

> **Gap.** The automated, encrypted, off-machine nightly backups of [ADR-0019](adr/0019-backups-and-master-key.md) are **not implemented yet**. Until they are, take manual dumps.

```bash
# Dump (custom format, compressed)
docker compose -f infra/compose.yaml exec -T postgres \
  pg_dump --username=portfriendlio --dbname=portfriendlio --format=custom > "portfriendlio-$(date +%F).dump"

# Check that it restores, into a throwaway database
docker compose -f infra/compose.yaml exec -T postgres createdb --username=portfriendlio restore_check
docker compose -f infra/compose.yaml exec -T postgres pg_restore --username=portfriendlio --dbname=restore_check < "portfriendlio-$(date +%F).dump"
docker compose -f infra/compose.yaml exec -T postgres dropdb --username=portfriendlio restore_check
```

A dump contains every user's data: amounts stay encrypted under the master key, the rest doesn't. Encrypt it, keep it off this machine and away from the master key, and never put it in the repository (`*.dump` is git-ignored).

## 7. Troubleshooting

**First look.** `just ps` shows each container's health. For one that stays `unhealthy` or `starting`:

```bash
just logs api                                                 # what the service says
docker inspect --format '{{json .State.Health}}' portfriendlio-api-1   # the last healthcheck results
```

Containers are named `portfriendlio-<service>-1`. A service that depends on an unhealthy one never starts (start order: postgres → migrate → api → web, worker → caddy; egress → importer).

#### "password authentication failed for user "pfl_api"" (or `pfl_worker`, `pfl_migrator`)

The api, the worker or the migrate job can't log in. Two causes:

- **The database volume predates the three roles.** `just logs postgres` shows `Role "pfl_api" does not exist`. The roles are created only when the volume is first initialised: `just nuke`, then `just up` (the one-time upgrade at the top of this page).
- **The password files were regenerated** after the volume was created, so they no longer match the role. Restore the old files, set the new password on the role ([Rotate a secret](#rotate-a-secret)), or, if the data is disposable, `just nuke` then `just up`.

#### The migrate job failed: api and worker never start

`just up` stops with `service "migrate" didn't complete successfully: exit 1`; `just ps` shows `migrate` as `Exited (1)` and the api and the worker as `Created`. `just logs migrate` says why. Fix the cause, then `just up` again: it runs the job again and starts the rest once it succeeds.

#### "Found orphan containers ([portfriendlio-postgres-test-1])"

Harmless. The test database from `just test-db` is defined in `infra/compose.dev.yaml` only, so commands that use `infra/compose.yaml` alone (`just up`, `just migrate`…) don't know it. `just down` removes it.

#### "port is already allocated" / "address already in use"

Another program uses 8443, 8080, 3001, 5432 or 55439 (test database). Find it with `netstat -ano | findstr :8443` (Windows; the last column is the process id) or `lsof -i :8443` (macOS, Linux). Or move PortFriendLio: set `PFL_HTTPS_PORT` in `.env` **and** `PUBLIC_ORIGIN` to match (`https://localhost:<port>`), then `just up`.

#### A localhost page is forced to HTTPS

Caddy sends `Strict-Transport-Security` for `localhost`, and browsers apply it to the host name on every port. After visiting `https://localhost:8443`, the browser upgrades `http://localhost:3000` (the native Next.js dev server) to HTTPS, which fails. Use `http://127.0.0.1:3000` instead, or delete the `localhost` entry at `chrome://net-internals/#hsts` (`edge://net-internals/#hsts` in Edge).

#### Certificate warning even after trusting the CA

The local CA was recreated (`just nuke`, or the `caddy_data` volume was deleted): remove the old trust, then `just ca-cert` and trust the new one. Firefox keeps its own store ([§2](#trust-the-local-certificate-authority)). Restart the browser after any change.

#### `curl` on Windows: `CERT_TRUST_REVOCATION_STATUS_UNKNOWN`

Windows' TLS stack wants to check revocation, and a local CA publishes no revocation list. Add `--ssl-no-revoke` (the certificate chain is still verified).

#### `just psql`: no prompt, or "the input device is not a TTY"

Your terminal isn't seen as a TTY by Windows programs (older Git Bash/mintty setups). Run it from Windows Terminal with the Git Bash profile, or prefix it: `winpty just psql`.

#### Git Bash rewrites container paths

`docker exec api cat /run/secrets/x` fails with `C:/Program Files/Git/run/secrets/x`: Git Bash turned the container path into a Windows path. Prefix the command with `MSYS_NO_PATHCONV=1` (the justfile already sets it). For bind mounts, give Docker a Windows path: `-v "$(pwd -W):/repo"`.

#### The importer can't reach a provider

The egress proxy allows only `CONNECT api.anthropic.com:443`. `just logs egress` shows each request; refusals read `status=403 result=TCP_DENIED`. Widening the allowlist (`infra/egress/squid.conf`) is a security decision: update [THREAT_MODEL](THREAT_MODEL.md), [ADR-0012](adr/0012-network-segmentation-single-entry.md) and [SERVICE_CONTRACTS §6](SERVICE_CONTRACTS.md#6-egress-proxy) in the same pull request.

#### AI file reading is off although the key is set

The importer reads `anthropic_api_key.txt` at startup: restart it after editing the file. An empty file means "disabled".
