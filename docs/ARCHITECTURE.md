# PortFriendLio — Architecture overview

> Status: core architecture settled on 2026-12-01. The "why" behind each choice lives in [`docs/adr/`](adr/).
> Product context: [`PRODUCT.md`](PRODUCT.md). Visual identity: [`BRAND.md`](BRAND.md).

## Goal and principles

PortFriendLio lets private circles of friends share their PEA/CTO portfolios **as weights, never amounts**, follow each other's trades with the **reason** behind them, and get a **suggested order sized to their own budget**, which they then place themselves at their broker. The architecture follows from a few rules:
- **Amounts are secret by design.** They are encrypted per user inside the app, and the only things that leave a user's scope are percentages.
- **The API is the single source of truth.** The frontend is never trusted.
- **History is never rewritten.** The data model is an append-only ledger.
- **Anything slow or external happens asynchronously**, behind replaceable adapters.
- **One door to the outside world**, and the code that touches untrusted files sits in a sandbox.

## System context

```mermaid
flowchart LR
  user(["Friend on a phone<br/>installed PWA"])
  visitor(["Visitor<br/>public demo, fake data"])
  pfl["PortFriendLio"]
  ai["AI file reader<br/>opt-in users only"]
  md["Market data<br/>EOD prices, FX, splits"]
  mail["Email provider<br/>magic links"]
  push["Web Push services<br/>browser vendors"]

  user -- HTTPS --> pfl
  visitor -- HTTPS --> pfl
  pfl -- "files of consenting users" --> ai
  pfl -- "daily prices" --> md
  pfl -- "sign-in links" --> mail
  pfl -- "notifications" --> push
```

## Containers and networks

Everything runs with **Docker Compose**: the same file locally and on a future server. Services are split **by role, not by business domain**. Business domains (circles, portfolios, trades, follows, chat) are modules *inside* `api` ([ADR 0002](adr/0002-services-split-by-role-docker-compose.md)).

```mermaid
flowchart TB
  outside(("Internet / Tailscale"))

  subgraph edge["network: edge"]
    caddy["caddy<br/>TLS + security headers<br/>only published ports: 80/443"]
    web["web<br/>Next.js: UI only"]
    api["api<br/>Rust (Axum + SQLx)<br/>business rules, auth, crypto"]
  end

  subgraph data["network: data (internal)"]
    pg[("postgres<br/>ledger, projections, outbox")]
    worker["worker<br/>Rust: jobs, prices,<br/>notifications"]
    migrate["migrate<br/>one-shot: schema migrations"]
  end

  subgraph sandbox["network: sandbox (internal)"]
    importer["importer<br/>Rust: untrusted files<br/>no DB, no keys"]
    egress["egress proxy<br/>allowlist: AI provider only"]
  end

  outside <-- "HTTPS + WebSocket" --> caddy
  caddy -- "/" --> web
  caddy -- "/api" --> api
  caddy <-- "WebSocket /api/ws<br/>chat + live updates" --> api
  web -- "generated typed client" --> api
  api --> pg
  worker --> pg
  migrate -.->|"runs first, then exits"| pg
  api -- "internal token" --> importer
  importer --> egress
  egress --> aiext["AI provider"]
  worker --> ext["market data · email · push"]
```

| Service | Role | Reaches |
|---|---|---|
| `caddy` | The only container with published ports. HTTPS, security headers, routing (`/` → web, `/api` → api), and WebSocket upgrades on `/api/ws`. | web, api |
| `web` | Next.js PWA. Renders screens and holds no business rules. Calls the API through a TypeScript client generated from its OpenAPI spec ([ADR 0004](adr/0004-nextjs-ui-only-generated-api-client.md)). | api |
| `api` | Rust. All rules, authorization, encryption, money maths. Sits on all three networks. | postgres, importer |
| `worker` | Rust, same codebase as `api`. Runs outbox jobs, nightly prices, reminders and push/email. | postgres, outbound providers |
| `migrate` | One-shot job: applies database migrations as the schema owner, then exits. `api` and `worker` start only after it succeeds ([ADR 0025](adr/0025-row-level-security-three-db-roles.md)). | postgres |
| `importer` | Rust. Parses untrusted uploads and calls the AI reader. **No database route, no encryption keys.** | egress proxy only |
| `egress proxy` | A tiny proxy that only lets the importer reach the AI provider's domain. | AI provider |
| `postgres` | The database, never exposed. Admin access goes through an SSH tunnel. | — |

## Key flows

### (a) A friend logs a trade manually

Saving the trade and saving its "to do" job happen in **one transaction**. A notification can't be lost, and none is ever sent for a trade that wasn't saved ([ADR 0011](adr/0011-transactional-outbox-postgres-queue.md)).

```mermaid
sequenceDiagram
  autonumber
  actor C as Camille (owner)
  participant W as web
  participant A as api
  participant DB as postgres
  participant K as worker
  actor F as Followers

  C->>W: Log trade (ticker, side, qty, price, reason)
  W->>A: POST /trades (typed client)
  A->>A: Check session (2FA) and ownership, validate
  A->>A: Encrypt amounts with Camille's data key
  A->>DB: BEGIN
  A->>DB: Append operation to the ledger
  A->>DB: Update projections (positions, weights)
  A->>DB: Insert outbox job "trade.published"
  A->>DB: COMMIT
  A-->>W: 201 Created (weights only)
  W-->>C: Trade published
  K->>DB: Claim job (FOR UPDATE SKIP LOCKED)
  K->>DB: Create one thread per circle
  K->>F: Push / email notifications
  K->>DB: Mark job done (handlers are idempotent)
```

### (b) Opt-in file import (screenshot, PDF, CSV)

AI reading is **opt-in per user** and the consent can be revoked. Without it, no file is sent to an external AI, and manual entry stays available. Extracted lines only ever become **drafts**.

```mermaid
sequenceDiagram
  autonumber
  actor C as Camille (owner)
  participant A as api
  participant I as importer (sandbox)
  participant E as egress proxy
  participant AI as AI provider
  participant DB as postgres

  C->>A: Upload screenshot / PDF / CSV
  A->>DB: Check AI-reading consent
  alt no consent
    A-->>C: Refused: manual entry stays available
  else consent given
    A->>I: Forward file (internal token)
    I->>I: File type and size checks
    I->>E: Extraction request
    E->>AI: Allowlisted domain only
    AI-->>I: Extracted lines
    I-->>A: Lines (file discarded, never stored)
    A->>A: Validate, diff against the ledger (snapshots)
    A->>DB: Save as drafts
    A-->>C: "2 drafts to confirm"
    C->>A: Confirm draft + reason
    A->>DB: Same path as a manual trade (ledger + outbox)
  end
```

### (c) A follower gets a suggested order

The computation only uses the trade's **weight** (shareable) and the follower's **own** budget. The leader's amounts are never involved.

```mermaid
sequenceDiagram
  autonumber
  actor H as Hugo (follower)
  participant W as web
  participant A as api
  participant DB as postgres

  H->>W: Open Camille's trade
  W->>A: GET suggested order for this trade
  A->>DB: Load trade weight (+3.0 %) and Hugo's follow budget (encrypted)
  A->>A: Decrypt budget with Hugo's key: 3.0 % × 5,000 € = 150 €
  A->>A: 150 € / last price ≈ 1 share; PEA-eligibility check
  A-->>W: ≈ 150 € → 1 share + "not investment advice"
  W-->>H: Suggested order; Hugo places it at his own broker
```

### (d) Joining a circle

There is no public sign-up: an account is created only by accepting a circle invitation ([ADR 0023](adr/0023-invite-only-accounts-founder-bootstrap.md)). An invite link only lets someone **ask** to join. Their email is verified and their account set up first, then a circle admin decides ([ADR 0026](adr/0026-invitation-links-admin-approval.md)). Before sign-in the API doesn't know who is asking, so row-level security would show nothing; the link and email lookups go through narrow database functions ([ADR 0025](adr/0025-row-level-security-three-db-roles.md)).

```mermaid
sequenceDiagram
  autonumber
  actor L as Léa (newcomer)
  participant A as api
  participant DB as postgres
  participant K as worker
  actor C as Camille (circle admin)

  C-->>L: Shares the circle's invite link (e.g. in a group chat)
  L->>A: Open the invite link
  A->>DB: Find the link by its token hash (not expired, not revoked)
  A-->>L: Preview: circle name and who invited, nothing else
  L->>A: Ask to join, with her email
  A->>DB: Create join request (pending) + outbox job "send magic link"
  A-->>L: "Check your email" (same answer for any email)
  K->>L: Magic-link email
  L->>A: Open the magic link
  A->>DB: Mark the email as verified
  alt no account yet
    L->>A: Create account, enroll a passkey (or TOTP)
    A-->>L: Recovery codes + session cookie
  else already has an account
    L->>A: Sign in with a passkey (or TOTP)
  end
  A->>DB: Request now awaits approval + outbox job "notify admins"
  K->>C: Push: "Léa asks to join"
  C->>A: Approve or reject (one tap)
  A->>A: Policy check: Camille is an admin of this circle
  alt approved
    A->>DB: BEGIN, add membership, close request, outbox job, COMMIT
    K->>L: Push: "You're in"
    L->>A: Open the circle as a member
  else rejected
    A->>DB: Close the request as rejected
    Note over L: Neutral message, no access to the circle
  end
```

## Data model overview

The core is a **ledger**: an append-only log of operations, like a bank statement. Everything else is a **projection** computed from it, and can be rebuilt at any time ([ADR 0009](adr/0009-ledger-and-projections.md)).

```mermaid
flowchart LR
  ops["Ledger (append-only)<br/>buy · sell · deposit · withdrawal<br/>dividend · correction"]
  pos["Positions<br/>(rebuildable cache)"]
  wts["Weights %<br/>(shared with circles)"]
  perf["Performance %<br/>per trade, per portfolio"]
  ops --> pos --> wts
  ops --> perf
```

| Data | Stored as | Who sees it |
|---|---|---|
| Ledger operations: quantity, price, fees, cash amounts | **Encrypted** with the owner's data key | Owner only |
| Operation metadata: type, ticker, timestamps, source, reason, "logged late" flag | Plain | Owner + their circles |
| Positions (quantities, cost basis) | **Encrypted** projection | Owner only |
| Weights, trade size in %, performance in % | Plain projection | Owner + their circles |
| Follow budgets | **Encrypted** with the follower's key | Follower only |
| Per-user data keys | **Encrypted** with the master key (envelope) | Never readable from the DB alone |
| Circles, memberships, threads, Ideas, outbox jobs | Plain | Per circle membership |

Corrections are new operations that compensate earlier ones. Nothing is updated in place or deleted, so the honest track record from the product spec comes for free. All money maths uses exact decimals: `rust_decimal` in Rust, decimal strings in JSON, and no money maths in the frontend ([ADR 0008](adr/0008-exact-decimal-money.md)).

## Security model (summary)

- **Authentication** ([ADR 0006](adr/0006-passwordless-two-factor-auth.md)): every sign-in is two-factor, with no passwords and no SMS. Either a passkey, or an email magic link plus an authenticator-app code. Recovery codes are issued at sign-up, and sessions use secure cookies on the same origin.
- **Invite-only accounts** ([ADR 0023](adr/0023-invite-only-accounts-founder-bootstrap.md)): no public sign-up. An account is created only by accepting a circle invitation. The founder's account comes from `api admin create-founder`, run on the server, which prints a one-time enrollment link.
- **Sessions** ([ADR 0024](adr/0024-server-side-sessions-step-up-reauth.md)): an opaque random token in the `__Host-pfl_session` cookie (`HttpOnly`, `Secure`, `SameSite=Strict`), with only its hash in Postgres. Sessions last 30 days at most and end after 7 idle days. Users can revoke one device or all of them. Adding a passkey, regenerating recovery codes or deleting the account needs a re-authentication within the last 10 minutes. CSRF is blocked by `SameSite=Strict` plus an Origin check on every state-changing request.
- **Invitations** ([ADR 0026](adr/0026-invitation-links-admin-approval.md)): an invite link is a hashed, revocable token that expires after 7 days. It only creates a **join request**, which a circle admin approves, so a leaked link alone gets nobody in.
- **Encryption** ([ADR 0007](adr/0007-app-level-envelope-encryption.md)): amounts are encrypted in the app with **per-user data keys**, themselves wrapped by a **master key** kept outside the database. A leaked database or backup shows ciphertext. Deleting an account destroys its key (**crypto-shredding**), so its amounts become unreadable even in old backups. The server holds the master key, so the operator could technically decrypt. This is accepted and disclosed in the privacy policy.
- **Authorization is the top risk** ([ADR 0020](adr/0020-threat-model-and-authorization.md)). The likeliest attack is a curious member trying to read another circle's data. A central, deny-by-default policy layer checks membership and ownership on every route. An automated test matrix covers every route × every role, and PostgreSQL row-level security acts as a second safety net. The frontend is never trusted, and the browser never holds a secret.
- **Data isolation in the database** ([ADR 0025](adr/0025-row-level-security-three-db-roles.md)): three roles. `pfl_migrator` owns the schema and is used only by the one-shot `migrate` job, which must succeed before `api` and `worker` start. `pfl_api` and `pfl_worker` own nothing and can't bypass row-level security, which is forced on every user table. Each request sets its user for one transaction only; without a user, the database returns no rows. The worker runs each job on behalf of that job's user. The bootstrap superuser is used only by the Postgres container itself. Even a bug in the API or the worker can't return another circle's rows.
- **Threat model**: [`THREAT_MODEL.md`](THREAT_MODEL.md) lists the assets, trust boundaries, ranked attackers and a STRIDE table per service, with the residual risks we accept.
- **Network** ([ADR 0012](adr/0012-network-segmentation-single-entry.md)): Caddy is the single entry point. `data` and `sandbox` are internal networks, and the importer can't reach the database or the keys. Its only way out is the egress proxy's allowlist.
- **External services** sit behind ports and adapters ([ADR 0010](adr/0010-hexagonal-ports-and-adapters.md)), so a provider can be swapped or faked (demo, tests) without touching business rules.

## Realtime, observability and reliability

- **Realtime chat and live updates** ([ADR 0017](adr/0017-realtime-websocket-listen-notify.md)):
  - Each open screen keeps a **WebSocket** that goes client ↔ caddy ↔ api, so the server can push as soon as something happens; the client doesn't have to poll.
  - Fan-out uses **PostgreSQL LISTEN/NOTIFY**. A NOTIFY is only delivered when its transaction commits, so a message is never announced unless it was saved, and no Redis is needed.
  - The notification carries only ids. Clients fetch the content through the normal, authorized API.
- **Observability** ([ADR 0018](adr/0018-observability-opentelemetry.md)):
  - **OpenTelemetry** collects logs (the logbook), metrics (the dashboard counters) and traces, which follow one request across web → api → worker / importer like a tracked parcel.
  - A local dashboard is **started on demand**.
  - Amounts and personal data are **redacted automatically** before anything is written to logs.
- **Backups and the master key** ([ADR 0019](adr/0019-backups-and-master-key.md)):
  - We accept losing at most **24 h** of data (RPO) and aim to be back up within **1 h** (RTO).
  - Every night an **encrypted dump** is taken and copied **off the machine**, keeping 7 daily and 4 weekly copies.
  - **Automated restore tests** prove the backups actually work.
  - The **master key is backed up separately** in a password manager. Without it, every encrypted amount is lost for good, backups included.

## Development environment

- **Local-first** ([ADR 0013](adr/0013-local-first-deployment-dev-prod-parity.md)): for now the app runs only on the developer's PC. The same Compose file will run on a server later (dev/prod parity). Configuration comes from a git-ignored `.env`, documented by `.env.example`.
- **Day to day**: Rust and Next.js run natively; Postgres and a fake mail server run in Docker. The full Compose stack is used for end-to-end tests and prod-like runs.
- **Phone testing**: Tailscale gives the phone a private, encrypted path to the PC with real HTTPS, so passkeys, push and PWA install behave as in production. Nothing is opened to the internet.
- **Quality gates** ([ADR 0016](adr/0016-ci-quality-gates.md)): GitHub Actions runs lint, type checks, unit tests (thorough on money and weights), browser end-to-end tests against the Compose stack, and security scans (secrets, dependencies, CodeQL). No automatic deployment yet.
- **Contract first** ([ADR 0027](adr/0027-contract-first-api.md)): each wave starts by publishing its API contract, generated as OpenAPI from Rust code with stubbed handlers, and regenerating the web client. The backend and the web then build against it in parallel, CI fails on drift, and tests assert fixed expected values.
- **UI**: French and English from day one, plus light and dark themes ([ADR 0014](adr/0014-i18n-and-theming.md)). A public demo runs on fake data through the same adapters ([ADR 0015](adr/0015-public-demo-with-fake-data.md)).

## Pending decisions

- [x] **AI provider**: Claude Opus 5.5, opt-in, behind a strict schema, Rust validation and human confirmation ([ADR 0021](adr/0021-ai-file-reading-claude-opt-in.md)).
- [x] **Market data**: EODHD prices, ECB FX rates, OpenFIGI identifiers, nightly cache ([ADR 0022](adr/0022-market-data-eodhd-ecb.md)).
- [ ] **Mascot final artwork**: Lio v1 is adopted; its fix list is in [`BRAND.md`](BRAND.md).
- [ ] **Hosting** for the pilot and the public demo, once friends need to connect.
- [ ] **Before the pilot**: verify the AI provider's and market-data provider's terms (retention, display rights).

## Architecture Decision Records

| ADR | Decision |
|---|---|
| [0002](adr/0002-services-split-by-role-docker-compose.md) | Services split by role, run with Docker Compose |
| [0003](adr/0003-rust-backend-axum-sqlx.md) | Rust backend with Axum and SQLx |
| [0004](adr/0004-nextjs-ui-only-generated-api-client.md) | Next.js is UI only; typed API client generated from OpenAPI |
| [0005](adr/0005-postgresql.md) | PostgreSQL |
| [0006](adr/0006-passwordless-two-factor-auth.md) | Passwordless two-factor authentication |
| [0007](adr/0007-app-level-envelope-encryption.md) | App-level envelope encryption with per-user keys |
| [0008](adr/0008-exact-decimal-money.md) | Exact decimal money handling |
| [0009](adr/0009-ledger-and-projections.md) | Ledger and projections |
| [0010](adr/0010-hexagonal-ports-and-adapters.md) | Hexagonal architecture: ports and adapters |
| [0011](adr/0011-transactional-outbox-postgres-queue.md) | Transactional outbox and job queue in Postgres |
| [0012](adr/0012-network-segmentation-single-entry.md) | Network segmentation with a single entry point |
| [0013](adr/0013-local-first-deployment-dev-prod-parity.md) | Local-first deployment with dev/prod parity |
| [0014](adr/0014-i18n-and-theming.md) | French/English UI, light and dark themes |
| [0015](adr/0015-public-demo-with-fake-data.md) | Public demo with fake data |
| [0016](adr/0016-ci-quality-gates.md) | CI quality gates |
| [0017](adr/0017-realtime-websocket-listen-notify.md) | Realtime over WebSocket, fan-out via Postgres LISTEN/NOTIFY |
| [0018](adr/0018-observability-opentelemetry.md) | Observability with OpenTelemetry and log redaction |
| [0019](adr/0019-backups-and-master-key.md) | Backups (RPO 24 h, RTO 1 h) and master-key backup |
| [0020](adr/0020-threat-model-and-authorization.md) | Threat model (STRIDE) and central, deny-by-default authorization |
| [0021](adr/0021-ai-file-reading-claude-opt-in.md) | Opt-in AI file reading with Claude, behind three locks |
| [0022](adr/0022-market-data-eodhd-ecb.md) | Market data from EODHD, ECB rates and OpenFIGI, cached nightly |
| [0023](adr/0023-invite-only-accounts-founder-bootstrap.md) | Invite-only accounts; founder created by a server command |
| [0024](adr/0024-server-side-sessions-step-up-reauth.md) | Server-side sessions with step-up re-authentication |
| [0025](adr/0025-row-level-security-three-db-roles.md) | Row-level security with three database roles and a `migrate` job |
| [0026](adr/0026-invitation-links-admin-approval.md) | Invitation links create join requests approved by an admin |
| [0027](adr/0027-contract-first-api.md) | Contract-first API, generated from code, with fixed-expectation tests |
