# ADR-0021: Opt-in AI file reading with Claude, behind three locks

Status: Accepted
Date: 2026-12-03

## Context

Users can import trades and positions by uploading a broker file: a screenshot, a PDF trade confirmation (avis d'opéré), a CSV or an XLSX export. Every broker uses a different layout, so writing one parser per broker doesn't scale. An AI model that reads images and PDFs can extract the lines from any layout.

These files contain the most sensitive data in the app: real quantities, prices and sometimes account details. The feature is already **opt-in per user** ([ADR-0010](0010-hexagonal-ports-and-adapters.md)), it runs in the isolated `importer` ([ADR-0012](0012-network-segmentation-single-entry.md)), and the output is money data, where a wrong number is worse than no number.

## Options considered

- **A cloud model (Claude via the Anthropic API).** Reads screenshots, PDFs and tables reliably; supports a strict output schema. Files leave our infrastructure for the duration of the request.
- **A local model on the founder's PC.** Best privacy, but it needs a GPU, it is markedly weaker on blurry screenshots and dense PDFs, and it ties the feature to one machine.
- **No AI at all.** Manual entry only. Safe, but it removes the main way to avoid typing every trade.

Model choice within Claude: **Claude Opus 5.5** (best accuracy on numbers, about €0.03 per file) versus **Claude Haiku 5.5** (about 100 times cheaper, less reliable on digits). At pilot volume (~200 files a month), Opus 5.5 costs about €6 a month.

## Decision

We use **Claude Opus 5.5 through the Anthropic API**, called from the `importer` over plain HTTPS (there is no official Rust SDK), only for users who opted in. The model's output is never trusted on its own. Three locks stand between it and the ledger:

1. **A strict output schema.** The request uses structured outputs: the model must return exactly `{ticker, isin, side, quantity, price, currency, date}` per line, and anything else is rejected.
2. **Deterministic validation in Rust.** Quantity > 0, price > 0, a valid ISIN checksum, a known currency, a date not in the future and not before the portfolio's start. Lines that fail are flagged, never silently fixed.
3. **Human confirmation.** Every extracted line becomes a **draft** that the owner reviews and confirms (PRODUCT Q27). Nothing reaches the ledger without a person's click.

Supporting rules:

- **Prompt injection is expected.** An uploaded file may contain text written to steer the model. The model gets no tools and no access to other data; its only power is to fill the schema, and the three locks above still apply.
- **Data minimisation.** Each request carries one file and nothing else: no name, no user id, no other holdings. The file is deleted from the importer as soon as the response arrives and is never stored.
- **Refusals and failures** (a refusal stop reason, a timeout, an invalid schema) end as "couldn't read this file, please enter it manually", never as a guess.
- **Consent screen wording** states that the file is sent to Anthropic, that processing may happen outside the EU, and how long the provider keeps it. Anthropic's API terms (training use, retention period) must be checked and quoted exactly before the pilot.
- The AI reader stays behind its port, so a local model or an EU-hosted route (for example Claude on Google Cloud in an EU region) can replace it later with no change to the core.

## Consequences

- ✅ Any broker's file works on day one, with no per-broker parser.
- ✅ A misread number can't reach the ledger: schema, Rust checks and human review all have to pass.
- ✅ Cost is predictable and small (about €6 a month at pilot volume).
- ➖ Opted-in files leave our infrastructure and may be processed outside the EU. This is disclosed, consented to, and can be withdrawn at any time.
- ➖ We depend on an external provider's availability and terms; the port and the manual-entry fallback limit the impact.
- ➖ The consent screen and privacy policy must be kept in sync with the provider's actual terms.
