# ADR-0014: Internationalisation (FR/EN) and light/dark theming

Status: Accepted
Date: 2026-12-01

## Context

PortFriendLio targets French investors (PEA and CTO accounts), so the interface is **French first**. The repository is also a public showcase, and visitors may not read French. A mobile-first app is used in every lighting condition, and many people run their phone in dark mode.

Both translations and theming are cheap to build in from the start and painful to retrofit: every hard-coded string and colour becomes a hunt later.

## Options considered

- **French only, light only.** Fastest start, but excludes showcase visitors and needs a painful retrofit later.
- **Translations and themes added "later".** Every screen built meanwhile would need reworking.
- **Built in from day one:** all UI text goes through translation keys, and all colours go through design tokens.

## Decision

- **Two locales: French (default) and English.** Every user-facing string is a translation key. Numbers, dates and currencies are formatted per locale (`1 234,56 €` vs `€1,234.56`). Code, docs and commit messages stay in English.
- **Light and dark themes** follow the device's setting by default, with a manual toggle. Colours are design tokens (the "wood & river" palette), never hard-coded values, so both themes come from the same components.
- Accessibility is part of theming: text meets WCAG AA contrast (4.5:1) in both themes. Gains and losses are **never shown by colour alone**; they always carry ▲/▼ and a +/− sign.

## Consequences

- ✅ Showcase visitors can use the app and the demo in English.
- ✅ Dark mode and accessible contrast are there from the first screen.
- ✅ Brand changes are a token change, not a code hunt.
- ➖ Every string needs two translations, and missing keys must be caught (lint or test).
- ➖ Every screen must be checked in four combinations (FR/EN × light/dark).
