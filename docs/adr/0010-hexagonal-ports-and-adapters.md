# ADR-0010: Hexagonal architecture (ports and adapters)

Status: Accepted
Date: 2026-12-01

## Context

PortFriendLio depends on external services that will change over time:

- **market prices and FX rates.** The provider isn't chosen yet, and free scraped sources like Yahoo or Google Finance were rejected over licensing and reliability;
- **trade sources**: manual entry and file import now, broker APIs or aggregators (IBKR, Powens…) after the pilot;
- **email** for magic links and notifications;
- **an AI reader** that extracts lines from uploaded files.

If business code called these providers directly from many places, every provider change would mean editing core logic, and the core couldn't be tested without the network.

## Options considered

- **Call providers directly where needed.** Fastest to write, slowest to change.
- **Hexagonal architecture, also called "ports and adapters".** The core defines the interfaces it needs (**ports**), and each concrete provider is an **adapter** that plugs into a port. The core never knows which adapter is behind a port.

## Decision

We use ports and adapters for every external dependency:

| Port | Adapters (now / later) |
|---|---|
| Price & FX source | EODHD + ECB rates ([ADR-0022](0022-market-data-eodhd-ecb.md)) · **fake prices** (demo, tests) |
| Trade source | manual entry · file import via the importer · later IBKR, Powens |
| Email sender | transactional provider · local fake mailbox in dev |
| AI file reader | Claude via the Anthropic API ([ADR-0021](0021-ai-file-reading-claude-opt-in.md)) · fake reader (tests) |

**AI file reading is opt-in per user.** A user must explicitly consent before any of their files is sent to an external AI. Without consent, nothing leaves our infrastructure: the AI reader is simply not used for them, and manual entry stays fully available. Consent can be withdrawn at any time.

An analogy: travel plug adapters. The laptop (the core) stays the same in every country; only the adapter changes.

## Consequences

- ✅ Changing a provider means writing one new adapter, with no change to business rules.
- ✅ The public demo plugs in fake adapters, so its data is invented and costs nothing ([ADR-0015](0015-public-demo-with-fake-data.md)).
- ✅ The core is unit-tested without network access.
- ✅ AI consent is enforced at one point, the port, not scattered across the code.
- ➖ Some indirection and interface boilerplate.
- ➖ Port interfaces must be designed carefully. A leaky port (provider-specific fields) erodes the benefit.
