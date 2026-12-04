# ADR-0026: Invitation links with admin approval

Status: Accepted
Date: 2026-12-04

## Context

The product spec decided on 2026-12-01 (question Q13 of the product review) that people join a circle **directly** with an invite link, which admins can revoke or regenerate ([`PRODUCT.md`](../PRODUCT.md) §6). New members see the circle's **full history**.

Links travel. They get forwarded, pasted into the wrong group chat, screenshotted, and kept in chat backups and browser histories. With direct join, a leaked link is all a stranger needs to read every portfolio shared in the circle, history included. Since accounts are now created only through invitations ([ADR-0023](0023-invite-only-accounts-founder-bootstrap.md)), a leaked link would also let that stranger create an account.

## Options considered

- **Direct join by link** (the 2026-12-01 decision). The smoothest path, but a leaked link is enough to get in.
- **Personal invitations sent to one email address.** Strong, but the admin has to type every friend's address, while friends usually invite each other by dropping a link in a group chat.
- **A link that expires quickly.** It shortens the window but doesn't close it.
- **A link plus admin approval.** The link only lets someone *ask* to join. An admin sees who is asking, with a verified email, and approves or rejects in one tap.

## Decision

- Each circle has an **invite link** containing a **random, unguessable token**. **Only its hash is stored**, so a database leak reveals no working links.
- A link **expires after 7 days**. Circle admins can **revoke** it, or **regenerate** it, which issues a new link and kills the old one.
- Opening the link shows a **minimal preview**: the circle's name and the admin who issued the link, nothing about members or portfolios. The visitor isn't signed in yet, so this lookup goes through a narrow database function ([ADR-0025](0025-row-level-security-three-db-roles.md)).
- Using the link creates a **join request**:
  1. the visitor gives their email, and a **magic link verifies it**. The page answers the same way whether or not the email already has an account;
  2. a newcomer then **creates their account** and enrolls a passkey (or TOTP) ([ADR-0023](0023-invite-only-accounts-founder-bootstrap.md), [ADR-0006](0006-passwordless-two-factor-auth.md)); someone who already has an account just signs in;
  3. the circle's admins are notified, and one of them **approves or rejects the request in one tap**, seeing the requester's name and verified email.
- **Only an approved request makes someone a member.** Until then they see nothing of the circle. A rejected requester gets a neutral message.
- Join requests are rate-limited per link and per email.
- **This supersedes the direct join of product decision Q13.** [`PRODUCT.md`](../PRODUCT.md) §6 now describes the approval step.

An analogy: the link is the address of a private party. Knowing it gets you to the door, but the host still checks your name before you come in.

## Consequences

- ✅ A leaked or forwarded link alone gets nobody in. A person, not a token, decides who sees the circle's history.
- ✅ Admins approve someone whose email has been verified, not an anonymous click.
- ✅ Stored hashes, a 7-day expiry and revocation all limit what a forgotten link is worth.
- ➖ Joining is no longer instant: the new friend waits for an admin. Notifying the admins keeps the wait short.
- ➖ Admins can become a bottleneck until co-admins arrive after the pilot.
- ➖ Approval is only as good as the admin's attention. Showing the verified email helps, but an admin can still approve the wrong person.
- ➖ Someone with a leaked link can still create an account that belongs to no circle. It sees nothing, but accounts left without a circle or a pending request need a periodic clean-up.
- ➖ More states to build and test (pending, approved, rejected, link expired or revoked), each with rows in the authorization test matrix ([ADR-0020](0020-threat-model-and-authorization.md)).
