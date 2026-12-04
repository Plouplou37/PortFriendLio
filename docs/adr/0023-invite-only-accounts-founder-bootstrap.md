# ADR-0023: Invite-only accounts and founder bootstrap

Status: Accepted
Date: 2026-12-04

## Context

PortFriendLio is private by design: invite-only circles and no public discovery ([`PRODUCT.md`](../PRODUCT.md) §2 and §4). An account on its own is worth nothing, because everything a user sees comes from the circles they belong to.

A public sign-up form would still bring the usual costs: bots creating accounts, strangers' personal data stored for no reason, a sign-in email sent to any address someone types (which costs money and harms the sending domain's reputation), and one more public endpoint to defend.

Removing public sign-up creates a chicken-and-egg problem. Accounts come from invitations, invitations come from circle admins, and a circle admin needs an account. Someone has to be first.

## Options considered

- **Public sign-up, then join circles by invitation.** Familiar, but it keeps every cost above, and it creates accounts that belong to no circle.
- **Sign-up limited to an allowlist of emails** kept by the operator. It works, but the operator has to edit configuration for every new friend and becomes a bottleneck.
- **Invite-only accounts**: an account can only be created by accepting a circle invitation. For the very first account:
  - **"The first person to sign up becomes the admin."** Simple, but a race: whoever reaches a freshly deployed server first owns it.
  - **A founder seeded from configuration at startup.** No race, but it puts personal data in configuration files and runs again on every restart.
  - **A one-off admin command run on the server**, which prints a one-time enrollment link.

## Decision

- **No public sign-up.** There is no sign-up page and no sign-up endpoint.
- **An account can only be created by accepting a circle invitation** ([ADR-0026](0026-invitation-links-admin-approval.md)). The newcomer proves they control their email with a magic link, then enrolls a passkey (or an authenticator app for TOTP codes) and receives their recovery codes, as described in [ADR-0006](0006-passwordless-two-factor-auth.md).
- **The founder's account is created by an admin command on the server**: `api admin create-founder`. It prints a **one-time enrollment link**, which is random, single-use and short-lived, and of which only a hash is stored. The founder opens it on their phone and enrolls exactly like an invited friend would. Then they create the first circle and invite the others.
- The command is meant for an empty installation. **Once the founder has enrolled, it refuses to run again**, so it can never become a back door for creating accounts.
- Running it needs a shell on the server. Only the operator has one, and the operator is already trusted ([threat model](../THREAT_MODEL.md), attacker 5), so the command grants no new power.
- The sign-in page **answers the same way whether or not an email has an account**. Having an account on a private investing app among friends is itself personal information, so nobody can use the form to test who is a member.
- **The public demo stays separate** ([ADR-0015](0015-public-demo-with-fake-data.md)): visitors explore made-up data without an account, and demo users are seeded, never signed up.

An analogy: a private club with no front desk. You become a member only when a member sponsors you. The founder's card is printed by hand in the back office, once.

## Consequences

- ✅ No sign-up form for bots to abuse, no strangers' data, and no account without a circle.
- ✅ A smaller attack surface: an account can only start from a link a circle admin issued, and it sees nothing until an admin approves the join request.
- ✅ No "first visitor wins" race on a fresh server, and no personal data in configuration files.
- ➖ People can only join through a friend who is already inside. That is the point of a private app, but it rules out any organic growth.
- ➖ Bootstrapping is a manual step on the server, which has to be documented in the [runbook](../RUNBOOK.md).
- ➖ Account creation and circle joining become one flow, so it must be tested end to end, including its failure paths (expired link, rejected request).
