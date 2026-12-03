# ADR-0015: A public demo with made-up data

Status: Accepted
Date: 2026-12-01

## Context

PortFriendLio is private by design: invite-only circles, no public profiles. That's right for users but a problem for a **public showcase**, because visitors (recruiters, peers) can't see anything without an invitation. Showing real pilot data is out of the question.

## Options considered

- **Screenshots and a video only.** Safe, but static and unconvincing.
- **Public sign-up for a sandbox.** Visitors would have to create accounts, which brings spam, abuse and storage of strangers' data.
- **A one-click, read-only demo circle with invented data.**

## Decision

- An **"Explore the demo"** entry opens a **read-only** circle populated with **fictional people, portfolios, trades, Ideas and discussions**. No real names, no real data.
- Demo data is **fully isolated** from real data: separate demo users and circles that real users never see, and no path from the demo into private circles.
- Prices come from the **fake price adapter** ([ADR-0010](0010-hexagonal-ports-and-adapters.md)), so the demo costs nothing in market data and never shows licensed prices to the public.
- The demo is **reset nightly** to its seed state.
- The demo needs an always-on server, so it ships when hosting is decided ([ADR-0013](0013-local-first-deployment-dev-prod-parity.md)).

## Consequences

- ✅ Anyone can try the product in one click, without an account.
- ✅ Zero privacy risk: nothing in the demo is real.
- ✅ The seed data doubles as a realistic fixture for end-to-end tests.
- ➖ Seed data must be written and maintained as features evolve.
- ➖ The isolation between demo and real data must be tested like any other authorization rule.
