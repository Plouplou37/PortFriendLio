# ADR-0022: Market data from EODHD, ECB rates and OpenFIGI, cached nightly

Status: Accepted
Date: 2026-12-03

## Context

The app needs, for stocks and ETFs on Euronext, the main European exchanges and US exchanges:

- **end-of-day prices** to recompute weights and each trade's return;
- **daily FX rates** to show everything in EUR;
- **splits** (and ideally dividends) to keep positions correct;
- **identifier lookup** between ticker, ISIN and exchange, because broker files often show only an ISIN;
- **PEA eligibility**, to warn a follower when a suggested buy can't go into their PEA.

Prices are shown to other users, so the provider's **licence must allow display to end users**. The budget is about €30 a month in total ([ADR-0013](0013-local-first-deployment-dev-prod-parity.md)). Yahoo Finance and Google Finance were rejected earlier: no official API, and their terms forbid redistribution.

## Options considered

- **EODHD, "EOD All World" plan** (about $20 a month): broad coverage of European and US exchanges, end-of-day prices, splits, dividends and ISIN search through one API.
- **Twelve Data** or **Financial Modeling Prep**: comparable APIs, kept as fallbacks.
- **Scraping Yahoo or Google Finance**: free, but unreliable and against their terms. Rejected.
- **Real-time feeds**: expensive, and pointless when followers place orders by hand. Rejected.

These facts come from general knowledge, not from fresh research (the founder chose not to rerun it). **Prices, coverage and licence terms must be verified before the pilot.**

## Decision

| Need | Source |
|---|---|
| End-of-day prices, splits, dividends | **EODHD** (primary), behind the price port, with Twelve Data or FMP as fallback adapters |
| FX rates | **European Central Bank** daily reference rates (official, free) |
| Ticker ↔ ISIN ↔ exchange | **OpenFIGI** (free), with EODHD search as a complement |
| PEA eligibility | A rule, not a list: an issuer registered in the EU/EEA, or an ETF flagged as PEA-eligible; the user can override it. The app says "probably eligible", never "guaranteed" |

- **Nightly batch, never live.** The `worker` fetches prices and FX once a night through the outbox queue ([ADR-0011](0011-transactional-outbox-postgres-queue.md)) and caches them in Postgres. The app never calls the provider while serving a user.
- **Only held instruments are fetched**, which keeps API usage small and predictable.
- **Missing data is visible.** If a price is stale or missing, the app shows its date ("price as of…") rather than an invented value.
- **The public demo uses the fake-price adapter** ([ADR-0015](0015-public-demo-with-fake-data.md)), so no market-data licence question arises for the showcase.

## Consequences

- ✅ About €20 a month for data; with about €6 of AI ([ADR-0021](0021-ai-file-reading-claude-opt-in.md)) and €0 of hosting while local, the total is about €26, under the €30 budget.
- ✅ The provider can be swapped by writing a new adapter.
- ✅ A provider outage only delays the nightly refresh; the app keeps serving cached prices with their date.
- ➖ The licence must explicitly allow showing prices to the circle's members. If it doesn't, we switch providers before the pilot.
- ➖ The PEA rule is a heuristic and can be wrong at the edges (dual listings, funds without a clear flag). The override and the "probably" wording limit the harm.
- ➖ End-of-day data means weights lag the market by up to a day, which is accepted (PRODUCT Q23).
