# ADR-0017: Real-time updates over WebSocket, fanned out with Postgres LISTEN/NOTIFY

Status: Accepted
Date: 2026-12-01

## Context

Circles are social: a chat per circle, a thread on every Idea and Trade, and a feed that should update live while the app is open. When a friend posts a message or confirms a trade, everyone in that circle with the app open should see it within a second or two, without refreshing.

Constraints:

- One `api` service today, maybe several instances later ([ADR-0002](0002-services-split-by-role-docker-compose.md)).
- No extra infrastructure beyond Postgres if we can avoid it ([ADR-0005](0005-postgresql.md)), on a tight budget.
- Privacy: a message must only ever reach members of that circle.

## Options considered

- **Polling.** The app asks "anything new?" every few seconds, like checking the mailbox every minute. Trivial to build, but it's either slow (long interval) or wasteful (short interval), and drains phone batteries.
- **Server-Sent Events (SSE).** The server keeps a one-way stream open and pushes events. Simple and HTTP-friendly, but one-way only (sending still needs separate requests), and some proxies and mobile browsers handle long-lived streams poorly.
- **WebSocket.** A two-way connection stays open, like a phone call in progress: the server speaks as soon as something happens, and the client can send on the same line. Well supported by browsers, Caddy and Axum.
- **Fan-out between instances:** a dedicated broker (Redis pub/sub) vs **Postgres LISTEN/NOTIFY**, which is built into the database we already run.

## Decision

- Open apps connect to `api` over a **WebSocket**, through Caddy (`/api/ws`), authenticated with the same session cookie as HTTP calls ([ADR-0006](0006-passwordless-two-factor-auth.md)).
- The client **subscribes per circle**. The API **checks membership on every subscribe**, and drops subscriptions immediately when a member leaves or is removed. Authorization lives in the API, never in the client ([ADR-0004](0004-nextjs-ui-only-generated-api-client.md)).
- When something changes (message posted, trade confirmed), the writer issues a Postgres **`NOTIFY`** on a per-circle channel inside the same transaction. Each `api` instance **`LISTEN`s** and forwards the event to its open sockets subscribed to that circle. A notification is only delivered if the transaction commits.
- NOTIFY payloads carry **only ids and event types**, never content or amounts. Clients fetch the actual data through the normal authorized API.
- **Reconnection with catch-up:** the client remembers the **last seen message id** per circle. On reconnect it asks for everything after that id, so nothing is lost while the phone was offline or the socket dropped.
- Notifications to people who don't have the app open still go through the outbox and push ([ADR-0011](0011-transactional-outbox-postgres-queue.md)). WebSocket is only for live screens.

## Consequences

- ✅ Instant updates in chat and feeds, with low battery and network cost.
- ✅ No Redis: Postgres handles fan-out, and it works across several `api` instances.
- ✅ The catch-up mechanism makes delivery reliable even with flaky mobile connections.
- ✅ Membership is checked on every subscribe, so a removed friend stops receiving events at once.
- ➖ Long-lived connections need care: heartbeats, timeouts and reconnect backoff.
- ➖ NOTIFY payloads are limited (about 8 KB) and not persisted. That's acceptable because they only carry ids, and catch-up covers anything missed.
- ➖ At very large scale, a dedicated broker would be needed. That's far beyond pilot size.
