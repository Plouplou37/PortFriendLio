# ADR-0012: Network segmentation with a single public entry point

Status: Accepted
Date: 2026-12-01

## Context

Six containers run together ([ADR-0002](0002-services-split-by-role-docker-compose.md)). By default Docker puts them all on one network where everything can reach everything. That means a single compromised component, especially the `importer`, which parses **untrusted files**, could reach the database and the encryption keys ([ADR-0007](0007-app-level-envelope-encryption.md)).

## Options considered

- **One flat network.** Zero setup, but every service is one hop from Postgres.
- **Segmented private networks with one public entry.** Each service joins only the networks it needs. Only the reverse proxy faces the internet.
- **mTLS between all services.** Strong, but heavy to operate for one developer at pilot scale. It can come later.

## Decision

- **Caddy is the only point of contact with the outside world.** It's the only container that publishes ports (80/443). It terminates HTTPS (automatic certificates), adds security headers, and routes `/` → `web` and `/api` → `api`.
- **Three private Docker networks:**

| Network | Members | Purpose |
|---|---|---|
| `edge` | caddy, web, api | incoming HTTP traffic |
| `data` | api, worker, postgres | database access |
| `sandbox` | api, importer | file-reading requests |

- **The importer has no route to Postgres** and never sees encryption keys. It receives a file from `api` and returns extracted lines, which `api` turns into drafts.
- The importer's **only outbound access** is through an **egress proxy** that allows exactly one destination: the opted-in AI provider ([ADR-0010](0010-hexagonal-ports-and-adapters.md)). Everything else is blocked.
- **Postgres is never exposed.** Administration goes through an SSH tunnel.
- `api` and `importer` authenticate each other with an internal token.
- On a future server, the host firewall allows only SSH (key-only), 80 and 443.

## Consequences

- ✅ Defense in depth: a compromised importer reaches neither the database nor the keys, and can't send data anywhere but the AI provider.
- ✅ A small attack surface: one public entry, audited once.
- ✅ It's a clear, diagrammable security story ([ARCHITECTURE.md](../ARCHITECTURE.md)).
- ➖ More Compose configuration, and debugging across networks takes some care.
- ➖ The egress proxy is one more tiny container to maintain.
- ➖ The internal token is a shared secret to rotate. mTLS could replace it later.
