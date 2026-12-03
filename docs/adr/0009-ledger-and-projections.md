# ADR-0009: An append-only ledger with projections

Status: Accepted
Date: 2026-12-01

## Context

A friend buys 10 shares, later sells 5, then corrects a mistyped price. The product requires:

- **Honest track records**: no deletions, visible corrections, and a "logged late" badge for backdated trades.
- **Performance over time**: time-weighted return since tracking started, year-to-date, 1 year.
- **Snapshots**: a screenshot of positions is compared with the expected state to infer missing trades.
- Answers to questions like *"what did this portfolio look like on 1 March?"*

## Options considered

- **Mutable state (CRUD).** Store `LVMH: 10` and overwrite it with `LVMH: 5`. Simple, but history is lost, past data can be edited silently, and performance needs extra bookkeeping tables anyway.
- **Full event sourcing.** Every state change is an event, and the whole system is rebuilt from events, with frameworks, snapshots and versioned event schemas. Powerful but heavy for a small team.
- **An append-only ledger plus projections.** The financial history is an immutable log, like a bank statement or an accountant's journal, and everything else is computed from it.

## Decision

- Every financial operation is a **ledger entry** that is only ever **appended**: trade, deposit, withdrawal, dividend, split adjustment, **correction**. Entries are never updated or deleted. A correction is a new entry that references and compensates the one it corrects.
- Each entry records when it happened *and* when it was logged, which drives the "logged late" badge.
- **Positions, weights and performance are projections**: views computed from the ledger. The positions table is a **cache that can be rebuilt** from the ledger at any time.
- The ledger is not used for every domain. Circles, comments and settings stay ordinary tables. This is "event sourcing lite", applied only where history *is* the product.

An analogy: your bank doesn't store just your balance. It stores every operation, and the balance is their sum.

## Consequences

- ✅ The integrity rules come built in: nothing disappears, and every change leaves a trace.
- ✅ Any past state can be recomputed, which is needed for performance calculations and snapshot reconciliation.
- ✅ If a calculation bug is found, fix it and rebuild the projections from the ledger.
- ➖ Projections must be kept in sync with the ledger, either updated in the same transaction or rebuilt by the worker.
- ➖ It's more conceptual than CRUD, so newcomers need this ADR.
- ➖ Ledger amounts are encrypted ([ADR-0007](0007-app-level-envelope-encryption.md)), so projections are computed in Rust, not in SQL.
