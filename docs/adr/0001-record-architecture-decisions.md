# ADR-0001: Record architecture decisions

Status: Accepted
Date: 2026-12-01

## Context

PortFriendLio is built in the open as a public showcase. The interesting part of the project is not only the code but the **choices behind it**: why services are split the way they are, why amounts are encrypted inside the app, why there is no Kafka.

Those choices were made in a structured interview ("grilling") before any code was written. Without a written record, the reasoning fades, newcomers can't tell a deliberate trade-off from an accident, and the same debates come back.

## Options considered

- **No written record.** Zero effort, but the "why" lives only in people's heads.
- **One big design document.** Easy to start, but it grows into a wall of text, and it's hard to see when and why a single decision changed.
- **Architecture Decision Records (ADRs).** One short file per decision: the context, the options, the choice and its consequences. Numbered, never rewritten. A later decision *supersedes* an earlier one.

## Decision

We record every significant architecture decision as an ADR in `docs/adr/`, using a lightweight MADR-style template:

- `# ADR-NNNN: Title`, `Status`, `Date`
- `## Context` · `## Options considered` · `## Decision` · `## Consequences`

ADRs focus on **concepts** (patterns, infrastructure, security, data model). Library-level details are mentioned only when they embody a concept.

## Consequences

- ✅ Anyone reading the repo can see *why*, not just *what*.
- ✅ Changing our mind is cheap and visible: write a new ADR that supersedes the old one, and mark the old one `Superseded by ADR-XXXX`.
- ✅ It shows architectural reasoning in a public portfolio.
- ➖ A small writing cost on every significant decision.
- ➖ ADRs can drift from reality if a decision changes silently. Code review should ask for an ADR whenever a change contradicts one.
