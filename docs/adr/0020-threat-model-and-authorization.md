# ADR-0020: Threat model (STRIDE) and central authorization

Status: Accepted
Date: 2026-12-01

## Context

PortFriendLio stores very private data: what friends own, how much they invest, and why. The product must be **secure and reliable** before it is rich in features. We need a repeatable way to find threats, and a clear answer to the most likely one.

The most likely attacker is not a skilled hacker. It is a **curious friend**: someone already signed in and already a member of a circle, who changes an id in a request (`/portfolios/42` → `/43`) to see another circle's portfolio, someone's amounts or a follower's budget. This flaw, known as **IDOR/BOLA**, is the most common API vulnerability. It needs no skill, only curiosity.

## Options considered

- **Ad-hoc security reviews.** Cheap, but threats get missed and nothing is repeatable.
- **STRIDE per component.** A grid of six questions asked for every service: can someone **S**poof an identity, **T**amper with data, **R**epudiate an action, cause **I**nformation disclosure, **D**eny service, or **E**levate their privileges? It is systematic, well known, and fits a small team.
- **Authorization checked inside each handler.** Simple at first, but one forgotten check leaks data, and nobody notices because normal use never triggers it.
- **Central, deny-by-default authorization** with automated tests and a database-level safety net. More structure up front, but a forgotten check becomes a failing build instead of a silent leak.

## Decision

1. We maintain a **threat model** in [`docs/THREAT_MODEL.md`](../THREAT_MODEL.md) using **STRIDE** per component (caddy, web, api, worker, importer, postgres, egress proxy), with attacker profiles ranked by likelihood. The **curious friend** is the top risk.
2. **Authorization is central and deny-by-default.** Every API route declares its policy, and all checks (circle membership, resource ownership, role) go through one policy layer. Queries are scoped by the caller, so a guessed id returns "not found".
3. An **automated authorization test matrix** runs in CI: **every route × every role** (owner, circle member, other-circle user, anonymous). A route missing from the matrix fails the build.
4. **PostgreSQL row-level security** is the second net: even a handler bug can't return rows outside the caller's circles.
5. **Operator access is accepted and disclosed.** The master key sits on the server, because weights must be recomputed when prices move ([ADR-0007](0007-app-level-envelope-encryption.md)), so the operator could technically decrypt amounts. The privacy policy says so plainly.
6. The threat model is **reviewed at each new feature and before the pilot**, in the same pull request as the change.

## Consequences

- ✅ The likeliest attack is answered by design, by tests and by the database, which is three layers.
- ✅ Security becomes visible and checkable in the repo, a strong point for a public showcase.
- ✅ New routes can't ship without an explicit policy and tests.
- ➖ More upfront work for every route: a policy declaration and matrix rows.
- ➖ RLS adds complexity to migrations and to debugging queries.
- ➖ Honesty about operator access may worry some users. We accept that rather than promise something we can't keep.
