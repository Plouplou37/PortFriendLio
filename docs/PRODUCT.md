# PortFriendLio — Product spec (v1 & pilot)

> Status: product decisions settled on 2026-12-01 through a grilling session (Q1–Q36).
> Amended on 2026-12-04: user accounts are invite-only ([ADR-0023](adr/0023-invite-only-accounts-founder-bootstrap.md)), and an invite link now creates a join request that a circle admin approves, replacing Q13's direct join ([ADR-0026](adr/0026-invitation-links-admin-approval.md)).
> Tech stack and architecture: see [`ARCHITECTURE.md`](ARCHITECTURE.md) and the [ADRs](adr/).

## 1. Vision

Friends share their **PEA and CTO portfolios as weights, never amounts**, and follow each other's trades.
When someone buys or sells, the people following them see **what** was traded, **how much as a % of the portfolio**, and **why**.
They can **discuss it before and after**, and the app works out the matching order for **their own budget**.
The order itself is always placed by each user at their own broker.

## 2. Principles (non-negotiable)

| Principle | Meaning |
|---|---|
| Weights, never amounts | Friends never see € values, share quantities or cash balances. |
| No execution | The app never places orders, because that's a regulated activity in France. It suggests; the user places the order at their broker. |
| No money between users | Free. Nobody pays to follow a friend's portfolio. No tips. |
| Every trade has a why | A reason category is required on every trade. |
| Nothing publishes itself | Detected trades stay drafts until the owner confirms them. |
| No broker passwords, ever | The app never asks for, stores or uses broker usernames or passwords. |
| AI reading is opt-in | Files are only sent to an external AI for users who explicitly opted in, and they can withdraw consent at any time. Without consent, nothing is sent to an AI and manual entry stays available. |
| Private by default | Invite-only circles and accounts, no public sign-up, no public discovery. |
| Honest track records | No deletions, edits stay visible, late logging is flagged. |

## 3. Glossary

- **Circle**: a private, invite-only group of friends. Only members of the circle can see what's shared in it.
- **Join request**: a request to enter a circle, made through its invite link. A circle admin approves or rejects it; only an approved request makes someone a member.
- **Portfolio**: one account (one PEA or one CTO) belonging to one user.
- **Trade**: an executed buy or sell, with its reason, comment thread and source label.
- **Idea**: a post before a trade, open to discussion, that may become a Trade.
- **Follow**: a subscription to one portfolio inside a circle.
- **Follow budget**: the private € amount a follower sets aside to copy a portfolio, marked as PEA or CTO.
- **Draft**: a trade detected from a file or a snapshot, waiting for the owner to confirm it.
- **Snapshot**: data showing only current holdings (portfolio screenshot, positions CSV). The app works out the missing trades from it.
- **Source**: where a trade came from: *manual*, *screenshot*, *file*, *broker email*, *broker API* or *aggregator*.

## 4. Audience & scope

- Private, invite-only circles of real friends, roughly 5–50 people each. France-focused, **French UI**. No public profiles or discovery. Users must be 18 or over.
- **No public sign-up.** A user account can only be created by accepting a circle invitation. The founder's account is created by an admin command on the server ([ADR-0023](adr/0023-invite-only-accounts-founder-bootstrap.md)). Visitors use the public demo, with made-up data and no account.
- Accounts: **PEA and CTO**. Later: assurance-vie, PER, crypto.
- Instruments: **stocks and ETFs** on Euronext, the main European exchanges, and US exchanges (CTO only).
- **Mobile-first web app that installs on the home screen (PWA).** iPhones only allow push notifications for web apps installed this way. Desktop works but isn't the design target. Native apps only if the web app hits its limits.

## 5. Privacy model

| Circle members see | Nobody else ever sees |
|---|---|
| Weight of each position (%), cash weight (%) | € values |
| Trades as a % of the portfolio, execution price | Share quantities |
| Performance (%), each trade's return since it was made | Cash balance |
| Reasons, Ideas, comment threads | Deposits and withdrawals |

- The platform **stores amounts, encrypted**. It needs them to compute weights, performance and suggested orders.
- Accepted limit: weights plus one € figure someone mentions outside the app are enough to work out their totals.

## 6. Circles

- Whoever creates a circle is its admin. Admins can name co-admins (after the pilot).
- People join with an invite link. Opening it creates a **join request**: the person verifies their email, creates their account if they don't have one yet, and a circle admin **approves or rejects the request in one tap**. A leaked link alone is not enough to get in ([ADR-0026](adr/0026-invitation-links-admin-approval.md)). *This replaces the direct join decided in Q13.*
- Invite links expire after 7 days, and admins can revoke or regenerate them. Admins can remove members.
- Anyone can belong to several circles.
- **Lurkers are allowed**: you can follow people without sharing a portfolio yourself.
- Sharing a portfolio with a circle is **all or nothing**: weights, trades, reasons, Ideas and performance.
- New members see the **full history**. If someone stops sharing, the circle loses access to everything, history included.

## 7. Portfolios & logging

- **Starting positions**: manual entry (ticker, quantity, average purchase price) or, for users who opted in to AI reading, a file upload. Imported positions have no reasons, and performance starts on the import date.
- **Logging a trade**: ticker, buy or sell, quantity and price (all private); fees are optional. The app works out the % of the portfolio.
- **Reason**: a category is **required**, picked in one tap: *new conviction · adding to a position · taking profits · thesis broken · stop-loss · rebalancing · need cash*. Free text is encouraged but optional. Horizon (short, medium or long) and conviction (1–5) are optional.
- **Cash** shows as a line with its weight. Deposits and withdrawals are logged privately and never appear in the feed. Logging dividends is optional. Stock splits are adjusted automatically.
- **Integrity**: a trade is timestamped when it's logged. It can be backdated by up to 7 days, with a visible **"logged late"** badge. Trades can't be deleted; corrections keep a visible edit history.
- **Freshness**: each portfolio shows "last confirmed X days ago". After 30 days without a confirmation, the owner gets a reminder and the portfolio gets a **"may be outdated"** badge.

## 8. Ideas & trades

- **Idea**: attached to one of the author's portfolios. It has a ticker, the intended direction, a short pitch and an optional poll (👍 buy / 🤔 wait / 👎 don't).
  - Status goes from **open** to either **executed** (one tap turns it into a pre-filled Trade, with the thread linked) or **dropped** (optional reason).
  - Open Ideas close automatically after 30 days. Ideas never produce suggested orders.
- **Trade**: executed. It has a reason, a comment thread, a source label, and its return since it was made.
- General talk, and posts from members without a portfolio, go in the **circle chat**.

## 9. Following & suggested orders

- Following someone means subscribing to one of their portfolios inside a circle, with a private **follow budget** (€), marked **PEA or CTO**.
- **Buy**: the trade's % × your budget, giving a € amount and an approximate number of shares.
- **Sell**: shown as a fraction of the holding ("sold half his LVMH → sell half of yours").
- **When you start following**: a one-off shopping list that copies the current allocation within your budget.
- A **warning** appears when a suggested buy isn't PEA-eligible and your budget is in a PEA.
- In v1 the app doesn't track the follower's real holdings.
- The user always places the order themselves at their broker. Every suggestion carries a "not investment advice" notice.

## 10. Discussion & notifications

- Each circle has **one general chat**, plus **one thread per Idea and per Trade**. No custom channels.
- If the same trade is shared in two circles, each circle gets **its own thread**; one circle never sees another's comments.
- **Instant push notification** (with email as a fallback) for Ideas and Trades on portfolios you follow, and for @mentions.
- Everything else goes to the in-app feed, plus an optional daily summary email (after the pilot).

## 11. Performance & market data

- **Portfolio performance**: time-weighted return (TWR) since tracking started, year-to-date and over 1 year, compared with a benchmark the owner chooses. The default is MSCI World (net, in EUR); alternatives are CAC 40 (dividends reinvested), Stoxx 600 and S&P 500, all in EUR. *Comes after the pilot, because it needs deposits and dividends to be logged.*
- **Return of each trade** since it was made: *in the pilot*.
- **No leaderboard.**
- Prices are end-of-day or 15-minute delayed. Everything is shown in EUR, converted at the daily exchange rate. Each instrument carries a PEA-eligible flag.

## 12. Data sources

### Rules

- **Manual entry**: submitting the form confirms the trade, so it's published straight away.
- **Upload any file, opt-in only** (screenshot, avis d'opéré PDF, CSV, XLSX, statement). This is only available to users who gave explicit consent to AI reading, which they can withdraw at any time in their settings. AI extracts the lines and they become **drafts** in the owner's inbox. The file goes to an AI provider, is processed, and is deleted; it's never stored.
- **Without consent**, no file is ever sent to an external AI, and manual entry stays fully available.
- **Snapshots**: the app compares current holdings with what it expected and creates draft trades for the difference. If the price is unknown, it uses that day's closing price, marked **"estimated"**.
- Drafts get a reminder after 48 hours and are **never published automatically**.
- **Every Trade shows its source label.** Only broker APIs and aggregators count as **verified**. During the pilot, no trade is verified.
- **No broker credentials, ever.** No unofficial libraries such as pytr or degiro-connector.

### Research findings (2026-12-01, confidence varies; cross-check before building)

| Broker | Official access for a third-party app | Export | Trade confirmations | PEA |
|---|---|---|---|---|
| Fortuneo | None found | None found | PDF in customer area (optional email alert) | Yes |
| BoursoBank | None found | Positions CSV (snapshot only) | PDF in customer area | Yes |
| Bourse Direct | None found | Positions XLSX | Not confirmed | Yes |
| Trade Republic | None for securities | Transactions CSV + PDFs | PDF in app inbox | Yes |
| Degiro | None (unofficial only) | CSV / XLS / PDF | Emailed | No |
| Saxo | OpenAPI, needs a partner agreement | PDF / Excel | PDF per trade | Yes |
| IBKR | OAuth after a compliance review; Flex token for the user's own reports | CSV / XML | Emailed (opt-in) | Yes |
| Trading 212 | Personal API key; no sharing with third parties without consent | CSV | Emailed (reported) | No |
| XTB | API closed in March 2025 | Excel / PDF | Not confirmed | Yes |
| Revolut | None | PDF statements | Not confirmed | Not confirmed |
| CA / BNP / SG | PSD2 open-banking APIs cover payment accounts only | Not confirmed | Not confirmed | Yes |

Aggregators: **Powens** is the only one covering the PEA side broadly (BoursoBank, Fortuneo, Bourse Direct, Trade Republic, Degiro, the big banks). But pricing is by quote, trade history depth varies, and its connectors had outages when checked. Using it probably means acting as its agent, which needs a legal check. **SnapTrade** only covers Degiro, IBKR and Trading 212. **Plaid** investments is US/Canada only. **GoCardless** covers payment accounts only.

### Roadmap

1. **Pilot**: manual entry plus the opt-in AI file upload box.
2. Dedicated importers for the file formats the pilot group uses most.
3. **IBKR** via the Flex token each user creates (check IBKR's terms first).
4. **Powens**, if its quote is acceptable and a lawyer confirms how we'd be licensed.
5. **Saxo**, which needs a partner agreement.
6. Email forwarding: not in the pilot. Revisit if pilot users are mostly on IBKR, Degiro or Trading 212.

## 13. Legal

- A "not investment advice, you decide alone" notice at signup and on every suggested order.
- No order execution and no money between users.
- Data hosted in the EU, GDPR-compliant. Deleting an account removes that user's portfolios and trades from every circle; their comments show as "deleted user".
- **Lawyer check before any wider launch**: suggested orders are a grey area, and so is our status if we act as an aggregator's agent.

## 14. Pilot

- **Who**: the founder plus 5–9 friends who actually trade, including at least one whose portfolio others want to follow. **8 weeks.**
- **Success**: at the end, **at least half of those sharing still log their trades with a reason**, and **followers say at least one Trade or Idea changed a decision they made**. If that fails, more features won't fix it.
- **In the pilot**: circles and invite links with admin approval; portfolios shown as weights; manual trade entry; opt-in AI file upload with the draft inbox; Trades with reasons and threads; Ideas and polls; circle chat; follow budgets and suggested orders; push notifications; each trade's return; the "last confirmed" badge; cash as a balance the owner updates directly.
- **After the pilot**: TWR performance against a benchmark, with deposit and dividend logging; daily summary email; co-admins; per-broker importers; live connections (IBKR, then Powens, then Saxo); maybe email forwarding.

## 15. Open items

- [x] Tech stack (see [`ARCHITECTURE.md`](ARCHITECTURE.md))
- [x] Market data and FX provider: EODHD + ECB + OpenFIGI ([ADR-0022](adr/0022-market-data-eodhd-ecb.md)); verify the display licence before the pilot
- [x] AI provider for reading files: Claude Opus 5.5, opt-in ([ADR-0021](adr/0021-ai-file-reading-claude-opt-in.md))
- [ ] Check the AI provider's retention terms and write the consent screen wording
- [ ] Lawyer: suggested orders, aggregator agent status
- [ ] IBKR terms on Flex tokens used by a third-party app
- [ ] Powens quote
