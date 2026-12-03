# ADR-0008: Exact decimal arithmetic for money

Status: Accepted
Date: 2026-12-01

## Context

PortFriendLio computes portfolio weights, trade sizes as a % of a portfolio, suggested orders ("4% of a €5,000 budget"), and performance. Binary floating-point numbers can't represent most decimal values exactly. In JavaScript, `0.1 + 0.2 === 0.30000000000000004`. With money, these tiny errors add up into wrong totals, weights that don't sum to 100%, and off-by-a-cent suggestions.

Quantities are decimals too: some brokers allow fractional shares.

## Options considered

- **Floating point everywhere.** Simple, but wrong for money.
- **Integer cents.** Exact for euro amounts, but prices, fractional quantities and FX rates need more than two decimals, and juggling scales by hand invites bugs.
- **A decimal type.** Exact base-10 arithmetic with explicit precision and rounding.

## Decision

- **Rust:** every amount, price, quantity, weight and rate is a `rust_decimal::Decimal`, with explicit rounding rules where results are displayed or used for suggestions.
- **JSON between API and UI:** decimals travel as **strings** (`"1234.56"`), never as JSON numbers, so the browser never turns them into floats.
- **Frontend:** **no money math.** It only formats values for display (`Intl.NumberFormat`, locale-aware: `1 234,56 €` in French). If a calculation were ever unavoidable in the browser, it would use a decimal library, never `Number`.
- **Postgres:** values that are stored unencrypted (such as weights) use `NUMERIC`. Encrypted amounts are serialized decimal strings inside the ciphertext ([ADR-0007](0007-app-level-envelope-encryption.md)).

## Consequences

- ✅ Calculations are exact and reproducible, so unit tests can assert exact values.
- ✅ All financial logic lives in one tested place (Rust), consistent with [ADR-0004](0004-nextjs-ui-only-generated-api-client.md).
- ➖ Decimal arithmetic is slower than floats. That's irrelevant at our scale.
- ➖ String-encoded numbers in JSON need care in the generated client types, which mark them as `string`.
- ➖ Rounding policy must be explicit and tested (weights summing to 100%, display rounding vs internal precision).
