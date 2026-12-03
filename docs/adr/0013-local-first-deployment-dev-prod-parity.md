# ADR-0013: Local-first deployment with dev/prod parity

Status: Accepted
Date: 2026-12-01

## Context

The founder chose to run PortFriendLio **on their own computer first**, before paying for a server. The budget for later is €30/month at most. Some features behave differently without HTTPS on a real domain, notably passkeys, push notifications and PWA installation, and they need testing on a real phone.

The pilot with friends and the public demo will eventually need an always-on server.

## Options considered

- **Rent a VPS now** (e.g. a ~€5–10/month EU server). It would be production-like from day one, but it's a cost and an operations burden before there's anything to run.
- **Local only, with ad-hoc dev setups.** Cheap, but the risk is a "works on my machine" gap when moving to a server later.
- **Local first, with the same Compose file as a future server ("dev/prod parity", from the Twelve-Factor App method).**

## Decision

- The **same Docker Compose definition** runs locally now and on a server later. Everything that differs between environments (domains, secrets, keys, provider credentials) comes from **environment variables** in a `.env` file that is **never committed** (only a `.env.example` with placeholders is).
- During development, Rust and Next.js may run natively for fast feedback, with Postgres and a fake mail server in Docker. The **full stack** in Compose is the reference for integration and end-to-end tests.
- **Phone testing uses Tailscale**: a private, encrypted network between the founder's computer and phone, with a real HTTPS certificate. Passkeys, push and installation work as in production, and nothing is exposed to the public internet.
- **CI stays on GitHub Actions** ([ADR-0016](0016-ci-quality-gates.md)). There is **no automatic deployment** yet.
- The hosting choice (an EU VPS was discussed) is **deferred until the pilot starts**. Moving should be a copy of the Compose file and `.env`, plus one command.
- The repository lives outside cloud-synced folders such as OneDrive, which locked files and would try to sync build output (`target/`, `node_modules/`).

## Consequences

- ✅ Zero hosting cost while building.
- ✅ The move to a server is rehearsed every day locally.
- ✅ Realistic phone testing without opening any port to the internet.
- ➖ The pilot and the public demo can't happen until a server exists. That's an explicit later decision.
- ➖ The founder's computer must be on for anything to be reachable, even over Tailscale.
- ➖ Backups of a laptop-hosted database need special care (policy pending).
