# PortFriendLio — Threat model

> Status: accepted on 2026-12-01 ([ADR-0020](adr/0020-threat-model-and-authorization.md)). Method: **STRIDE**, applied to every service.
> Context: [`ARCHITECTURE.md`](ARCHITECTURE.md) · [`PRODUCT.md`](PRODUCT.md) · [ADRs](adr/).

The app must be **secure and reliable** first, and feature-rich second. This document lists what we protect, who might attack it, where the trust boundaries are, and the control that answers each threat. When a control isn't built yet, it is a requirement, not a nice-to-have.

## 1. What we protect

| Asset | Why it matters | Where it lives |
|---|---|---|
| **Amounts and quantities** (positions, prices, cash, fees) | The core promise: "weights, never amounts" | Ledger and positions, encrypted per user ([ADR-0007](adr/0007-app-level-envelope-encryption.md)) |
| **Follow budgets** | Reveal how much a follower invests | Encrypted with the follower's key |
| **The master key** | Unwraps every per-user data key | Server secret outside the DB, plus a password-manager backup ([ADR-0019](adr/0019-backups-and-master-key.md)) |
| **Identities and credentials** (passkeys, TOTP secrets, recovery codes) | Account takeover gives access to everything that user can see | `api` database tables, secrets hashed or encrypted |
| **Session tokens** | A stolen session acts as the user | `__Host-` cookie (HttpOnly, Secure, SameSite=Strict); only a hash in Postgres ([ADR-0024](adr/0024-server-side-sessions-step-up-reauth.md)) |
| **Invite links** | A leaked link could let a stranger ask to join a circle | Only a hash in Postgres; 7-day expiry, revocable, admin approval ([ADR-0026](adr/0026-invitation-links-admin-approval.md)) |
| **Circle membership** | Decides who sees which portfolio | Postgres |
| **Trade rationale, Ideas, chat** | Private conversations between friends | Postgres, visible per circle |
| **Uploaded files** (screenshots, PDFs, CSVs) | Contain real amounts; may also be malicious | Transit only: importer memory, never stored |

## 2. Trust boundaries

```mermaid
flowchart LR
  subgraph internet["Untrusted: internet"]
    client(["Browser / PWA"])
    attacker(["Attacker"])
  end

  subgraph host["Server (operator-controlled)"]
    caddy["caddy<br/>single entry"]
    subgraph edge["edge"]
      web["web"]
      api["api"]
    end
    subgraph data["data (internal)"]
      pg[("postgres")]
      worker["worker"]
    end
    subgraph sandbox["sandbox (internal)"]
      importer["importer<br/>untrusted files"]
      egress["egress proxy"]
    end
  end

  ai["AI provider<br/>(opt-in only)"]
  providers["market data · email · push"]

  client -- "B1: HTTPS" --> caddy
  attacker -. "B1" .-> caddy
  caddy --> web
  caddy --> api
  api -- "B2: data" --> pg
  worker --> pg
  api -- "B3: internal token" --> importer
  importer --> egress
  egress -- "B4: allowlist" --> ai
  worker -- "B5" --> providers
```

| Boundary | What crosses it | Rule |
|---|---|---|
| **B1** internet ↔ caddy | Every request and WebSocket | Nothing behind Caddy is published. Everything is authenticated, validated and rate-limited. |
| **B2** api/worker ↔ postgres | SQL | Internal network only, least-privilege DB roles, row-level security ([ADR-0025](adr/0025-row-level-security-three-db-roles.md)). |
| **B3** api ↔ importer | Untrusted files, extracted lines | The importer has no DB route and no keys. Its output is treated as untrusted input and only becomes drafts. |
| **B4** importer → AI provider | Files of users who **opted in** | Only through the egress proxy's allowlist. Consent is checked by `api` before forwarding. |
| **B5** worker → providers | Prices in, emails and pushes out | Responses validated. No amounts sent out, ever. |
| **Operator** | Shell and DB access to the host | Holds the master key. Accepted and disclosed (see §3, attacker 5). |

## 3. Who attacks, ranked by likelihood

1. **The curious friend: TOP RISK.** A legitimate, signed-in member of a circle who edits a request (`/portfolios/42` → `/43`, a circle id, a trade id) to see another circle's portfolio, someone's amounts or a follower's budget. This is IDOR/BOLA, the most common API flaw. It needs no hacking skill, only curiosity, and the attacker is already inside.
2. **An internet attacker.** Scans for vulnerabilities, injection, misconfigurations, exposed services, credential stuffing (there are no passwords to stuff), and denial of service. There is no public sign-up to abuse ([ADR-0023](adr/0023-invite-only-accounts-founder-bootstrap.md)).
3. **A malicious uploaded file.** A crafted PDF, image or CSV aimed at a parser bug, a decompression bomb, or CSV formula injection.
4. **A stolen phone or session.** Someone unlocks a borrowed or stolen phone, or a session cookie leaks. Sessions can be revoked one by one or all at once, and sensitive actions need a fresh re-authentication ([ADR-0024](adr/0024-server-side-sessions-step-up-reauth.md)).
5. **The operator.** Because the master key sits on the server, whoever runs it could technically decrypt amounts. The server needs this to recompute weights each night when prices move, so we can't avoid it. **We accept it and disclose it plainly in the privacy policy.**

## 4. STRIDE per component

STRIDE = **S**poofing · **T**ampering · **R**epudiation · **I**nformation disclosure · **D**enial of service · **E**levation of privilege.

| Component | Threat | Example | Mitigation | ADR |
|---|---|---|---|---|
| **caddy** | S | Fake site or downgrade to HTTP | TLS only, HSTS, automatic certificates | [0012](adr/0012-network-segmentation-single-entry.md) |
| | I | Clickjacking, sniffing, referrer leaks | CSP, `X-Frame-Options: DENY`, `Referrer-Policy`, `nosniff` | [0012](adr/0012-network-segmentation-single-entry.md) |
| | D | Flood of requests | Per-IP rate limits, request size limits, timeouts | [0012](adr/0012-network-segmentation-single-entry.md) |
| **web** | T | XSS injecting script through a trade reason or chat message | React escaping, strict CSP (no inline scripts), never `dangerouslySetInnerHTML` on user content | [0004](adr/0004-nextjs-ui-only-generated-api-client.md) |
| | I | A secret shipped in the browser bundle | No secrets in the frontend; the browser only holds the session cookie | [0004](adr/0004-nextjs-ui-only-generated-api-client.md) |
| | E | Hiding a button treated as access control | The UI is never trusted; every rule is enforced in `api` | [0004](adr/0004-nextjs-ui-only-generated-api-client.md) |
| **api** | S | Account takeover, session theft | Passkeys or magic link + TOTP; server-side sessions in a `__Host-` HttpOnly cookie, hashed in the DB, 30-day absolute and 7-day idle limits, revocable per device or all at once | [0006](adr/0006-passwordless-two-factor-auth.md), [0024](adr/0024-server-side-sessions-step-up-reauth.md) |
| | T | CSRF making a signed-in user post a trade | `SameSite=Strict` session cookie + Origin check on every state-changing request and on the WebSocket handshake | [0024](adr/0024-server-side-sessions-step-up-reauth.md) |
| | R | "I never logged that trade" | Append-only ledger with author, timestamp and source; visible edit history | [0009](adr/0009-ledger-and-projections.md) |
| | I | **Curious friend reads another circle's data (IDOR/BOLA)** | **Central deny-by-default policy layer + authorization test matrix + RLS** (§5) | [0020](adr/0020-threat-model-and-authorization.md), [0025](adr/0025-row-level-security-three-db-roles.md) |
| | I | Enumeration: probing which emails have an account, or guessing invite links | Same answer whether or not an email exists; random invite tokens stored as hashes; rate limits; pre-sign-in lookups only through narrow database functions | [0023](adr/0023-invite-only-accounts-founder-bootstrap.md), [0025](adr/0025-row-level-security-three-db-roles.md), [0026](adr/0026-invitation-links-admin-approval.md) |
| | E | A leaked invite link lets a stranger into a circle | The link only creates a join request that an admin approves; 7-day expiry; revocable | [0026](adr/0026-invitation-links-admin-approval.md) |
| | E | Someone holding an unlocked phone adds their own passkey or takes new recovery codes | Step-up: these actions need a re-authentication within the last 10 minutes | [0024](adr/0024-server-side-sessions-step-up-reauth.md) |
| | I | Amounts in API responses to others | Response types for others carry weights only; amounts are never serialized outside the owner's scope | [0007](adr/0007-app-level-envelope-encryption.md) |
| | D | Expensive endpoints or WebSocket floods | Per-user rate limits, pagination caps, max WebSocket subscriptions per session | [0017](adr/0017-realtime-websocket-listen-notify.md) |
| | E | Member promotes themselves to circle admin | Role changes go through the same policy layer and are tested in the matrix | [0020](adr/0020-threat-model-and-authorization.md) |
| **worker** | T | Job replayed twice sends a duplicate or wrong notification | Idempotent handlers keyed by job id | [0011](adr/0011-transactional-outbox-postgres-queue.md) |
| | I | Notification body leaks amounts | Notifications carry weights and ids only; content is fetched through the authorized API | [0017](adr/0017-realtime-websocket-listen-notify.md) |
| | I | A job bug reads another circle's data | Each job runs on behalf of its user, under the same row-level security as the API | [0025](adr/0025-row-level-security-three-db-roles.md) |
| | D | Provider outage blocks the queue | Retries with backoff, dead-letter state, jobs isolated from user requests | [0011](adr/0011-transactional-outbox-postgres-queue.md) |
| **importer** | T / E | Parser exploit from a crafted file | Sandbox network, no DB route, no keys, non-root container with a read-only filesystem, CPU/memory limits | [0012](adr/0012-network-segmentation-single-entry.md) |
| | D | Zip or decompression bomb, huge image | File-type allowlist (magic bytes), size and page limits, parsing timeouts | [0012](adr/0012-network-segmentation-single-entry.md) |
| | I | File sent to the AI without consent | `api` checks opt-in consent before forwarding; files discarded after extraction, never stored | [0010](adr/0010-hexagonal-ports-and-adapters.md) |
| | T | AI output used blindly | Extracted lines are validated, diffed and saved only as drafts the owner confirms | [0010](adr/0010-hexagonal-ports-and-adapters.md) |
| **postgres** | I | Leaked dump or backup | Amounts encrypted per user; backups encrypted; the master key stored separately | [0007](adr/0007-app-level-envelope-encryption.md), [0019](adr/0019-backups-and-master-key.md) |
| | E | SQL injection | SQLx compile-time-checked, parameterized queries only; least-privilege roles; RLS | [0003](adr/0003-rust-backend-axum-sqlx.md), [0025](adr/0025-row-level-security-three-db-roles.md) |
| | T / E | A buggy or compromised service changes the schema or skips RLS | `pfl_api` and `pfl_worker` own nothing, can't bypass RLS and can't change the schema; migrations run in a one-shot `migrate` job; the bootstrap superuser stays inside the Postgres container | [0025](adr/0025-row-level-security-three-db-roles.md) |
| | S | Direct connection from outside | Never published; internal network only; admin through an SSH tunnel | [0012](adr/0012-network-segmentation-single-entry.md) |
| **egress proxy** | I | Data exfiltration from a compromised importer | Domain allowlist (AI provider only); everything else denied and logged | [0012](adr/0012-network-segmentation-single-entry.md) |
| | S | DNS tricks to reach another host | Resolution and allowlisting done by the proxy, not by the importer | [0012](adr/0012-network-segmentation-single-entry.md) |

## 5. Authorization strategy (answer to the top risk)

Authorization bugs are invisible in normal use and catastrophic when found, so they get a dedicated design:

1. **Deny by default.** A route that doesn't declare its policy doesn't compile or fails at startup. There is no "open unless closed".
2. **One central policy layer.** Every handler calls the same policy functions, such as "can this user read this portfolio?", "is this user a member of this circle?" or "is this user the owner of this trade?". Checks are never re-written ad hoc in each handler.
3. **Load by ownership, not by id alone.** Queries always scope by the caller, e.g. *portfolio id AND shared with a circle the caller belongs to*, so a guessed id returns "not found", never someone else's data.
4. **Automated authorization test matrix.** CI runs **every route × every role**:

   | Role | Expected |
   |---|---|
   | Owner | Full access to their own data, amounts included |
   | Member of a circle the portfolio is shared with | Weights, trades, reasons, Ideas, performance %; **never amounts or budgets** |
   | Signed-in user from another circle | `404 Not found` (no existence leak) |
   | Anonymous | `401 Unauthorized` |

   A new route without a row in the matrix fails the build.
5. **PostgreSQL row-level security as the second net.** Even if a handler forgets a check, the database refuses rows outside the caller's circles. The service roles can't bypass it, and a transaction without a user sees no rows ([ADR-0025](adr/0025-row-level-security-three-db-roles.md)).
6. **Opaque identifiers.** Random UUIDs instead of sequential ids, so ids can't be enumerated. This is defence in depth, never the control itself.

## 6. Baseline controls

- **Headers and browser security**: strict Content-Security-Policy, HSTS, `X-Frame-Options: DENY`, `Referrer-Policy: same-origin`, `X-Content-Type-Options: nosniff`, `Permissions-Policy`.
- **Rate limiting** per IP at Caddy and per user in `api`; stricter on sign-in, magic links, TOTP and uploads.
- **CSRF**: a `SameSite=Strict` session cookie and an Origin check on every state-changing request; no separate CSRF token is needed ([ADR-0024](adr/0024-server-side-sessions-step-up-reauth.md)).
- **Input validation** at the API boundary with typed request models; decimals parsed as strings ([ADR-0008](adr/0008-exact-decimal-money.md)); CSV formula characters neutralized on export.
- **Uploads**: type allowlist by magic bytes, size and page limits, parsing in the sandboxed importer, files never stored.
- **Supply chain**: Dependabot, `cargo audit` / `npm audit`, CodeQL, pinned versions and lockfiles ([ADR-0016](adr/0016-ci-quality-gates.md)).
- **Secrets**: secret scanning before commit and on GitHub; `.env` git-ignored; the master key never in the repo.
- **Audit trail**: the append-only ledger records who did what and when ([ADR-0009](adr/0009-ledger-and-projections.md)).
- **Logs**: amounts, quantities, budgets and personal data are redacted automatically ([ADR-0018](adr/0018-observability-opentelemetry.md)).
- **Containers**: non-root users, read-only filesystems where possible, no published ports except Caddy's.

## 7. Reliability

Security includes not losing data:

- **Backups and the master key**: RPO 24 h, RTO 1 h, nightly encrypted dumps copied off the machine, automated restore tests, and the master key backed up separately ([ADR-0019](adr/0019-backups-and-master-key.md)).
- **No lost or doubled side effects**: transactional outbox and idempotent jobs ([ADR-0011](adr/0011-transactional-outbox-postgres-queue.md)).
- **Rebuildable state**: projections can be recomputed from the ledger after a bug fix ([ADR-0009](adr/0009-ledger-and-projections.md)).

## 8. Residual risks we accept

| Risk | Why we accept it | How we limit it |
|---|---|---|
| The operator could decrypt amounts | Weights must be recomputed server-side when prices move | Disclosed in the privacy policy; master key never in the DB or repo |
| Weights plus one € figure said aloud reveal a total | Inherent to sharing percentages | Explained to users at sign-up |
| A friend screenshots a portfolio | No app can prevent screenshots | Circles are invite-only; admins approve every join request and can remove members |
| A stolen session works until it is revoked or expires | Signing in on every visit is impractical on a phone | 7-day idle timeout, 30-day absolute limit, per-device revocation, step-up for sensitive actions ([ADR-0024](adr/0024-server-side-sessions-step-up-reauth.md)) |
| Opt-in AI reading sends files to a third party | Users chose it, consent can be withdrawn | Allowlisted egress, provider retention terms checked before the pilot |
| Losing the master key loses all amounts | The price of real encryption | Separate password-manager backup, documented recovery drill |

## 9. Review cadence

- **At each new feature** that adds a route, a data type or an external call: update this file and the authorization matrix in the same pull request.
- **Before the pilot opens to friends**: a full review of this document, plus a manual attempt at the "curious friend" scenarios.
- **After any security incident or near miss**: review, then add a regression test.
