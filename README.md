# PortFriendLio

**Follow your friends' portfolios: the trades, the weights and the reasons, never the amounts.**

PortFriendLio is a private web app for groups of friends who invest. Each person shares their **PEA** and **CTO** as weights (percentages only). When someone buys or sells, everyone following them sees **what** they traded, **how much as a % of the portfolio**, and **why**. The circle can discuss an idea before anyone trades. Each follower also gets the trade converted to the size of their own budget, then places the order themselves at their own broker.

> **Status: pre-code.** The product spec is settled. The tech stack is next.

## Core principles

- **Weights, never amounts.** Friends never see € values, share quantities or cash balances.
- **No order execution.** The app only suggests orders; you place them at your broker.
- **Every trade has a why.** A reason is required on every trade.
- **Nothing publishes itself.** Trades detected from files stay drafts until the owner confirms them.
- **No broker passwords, ever.**
- **Private by default.** Invite-only circles, no public discovery.

## How it works (pilot)

1. **Create a circle** and invite friends with a link.
2. **Add a portfolio** (one PEA or one CTO) by typing in positions or uploading any file from your broker (screenshot, PDF, CSV).
3. **Log trades** by hand, or by uploading the broker's confirmation. Pick a reason and add a note if you like.
4. **Post Ideas** before you trade and let the circle weigh in.
5. **Follow** a friend's portfolio with a private budget. Each of their trades becomes a suggested order sized to your budget.

## Documentation

- [`docs/PRODUCT.md`](docs/PRODUCT.md): the full product spec (principles, privacy model, circles, logging, following, data sources, legal, pilot scope, open items).

## Repository layout

```
docs/            Product documentation
.claude/skills/  Claude Code skills used on this project (e.g. /grill-me)
skills-lock.json Pinned versions of those skills (restore with `npx skills experimental_install`)
```

## Development

The tech stack hasn't been chosen yet. Setup instructions will go here.

**Secrets:** never commit `.env` files, keys or credentials. Use a `.env.example` with placeholder values. User uploads and local databases are ignored by `.gitignore` because they contain real portfolio amounts.

## Disclaimer

PortFriendLio is a tool for sharing information between friends. It is **not investment advice**, and it never places orders on anyone's behalf.
