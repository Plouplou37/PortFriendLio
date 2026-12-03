# ADR-0016: CI quality gates

Status: Accepted
Date: 2026-12-01

## Context

The repository is a public showcase of building **secure, reliable** software. It handles financial data, so a bug in weights or authorization is a trust problem, not a cosmetic one. There's one developer, assisted by AI agents working in parallel, so automated checks have to catch what review might miss.

The budget is €30/month at most, and deployment is local for now ([ADR-0013](0013-local-first-deployment-dev-prod-parity.md)).

## Options considered

- **Push to `main`, test manually.** Fast, but regressions reach `main` and nothing proves quality.
- **Pull requests with automated gates on GitHub Actions** (free for public repositories).
- **Gates plus a preview deployment per pull request.** Great for review, but every preview environment costs money and needs a server, which doesn't fit the budget or local-first hosting.

## Decision

- **`main` is protected.** Every change arrives through a **pull request**, and merging requires all checks to pass.
- **Checks on every PR:**
  - formatting and lint for Rust and TypeScript, including the FSD structure check (Steiger);
  - type checking, with the generated API client in sync with the API's OpenAPI description ([ADR-0004](0004-nextjs-ui-only-generated-api-client.md));
  - **unit tests**, with thorough coverage of money and weight calculations using exact decimals ([ADR-0008](0008-exact-decimal-money.md)) and of authorization rules;
  - **end-to-end tests in a real browser against the full Docker Compose stack** (all services, real Postgres);
  - successful builds of every container image.
- **Security automation:**
  - **secret scanning**, both as a pre-commit hook and through GitHub's built-in scanning;
  - **Dependabot** for vulnerable dependencies;
  - **CodeQL** static analysis.
- **No per-PR preview deployments** because of the budget. The full-stack end-to-end run in CI replaces them.

## Consequences

- ✅ `main` is always green and deployable, and the badges and history prove it publicly.
- ✅ Regressions in money math or access control are caught before merging.
- ✅ Leaked secrets and vulnerable dependencies are flagged automatically.
- ➖ Slower merges: the full-stack end-to-end job takes minutes.
- ➖ No clickable preview for reviewers. Screenshots or local runs replace it.
- ➖ CI configuration is itself code to maintain.
