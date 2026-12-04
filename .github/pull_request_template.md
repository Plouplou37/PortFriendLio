## What and why

<!-- What this changes, and the problem it solves. Link the ADR or issue if there is one. -->

## How it was verified

<!-- Commands run, tests added, screenshots for UI changes (fake data only). -->

## Checklist

- [ ] CI is green (Rust, web, end-to-end, security, infra, CodeQL).
- [ ] Tests cover the change; money and weight maths use exact decimals (ADR-0008).
- [ ] No amounts, quantities, budgets or personal data in logs, traces, API responses to others, or notifications (ADR-0018).
- [ ] New or changed routes have rows in the authorization test matrix (`docs/THREAT_MODEL.md` §5).
- [ ] No secrets, real names or real portfolio data in the diff.
- [ ] Docs updated where behaviour changed: ADR, `ARCHITECTURE.md`, `THREAT_MODEL.md`, `SERVICE_CONTRACTS.md`, `RUNBOOK.md`.
