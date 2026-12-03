# ADR-0006: Passwordless two-factor authentication

Status: Accepted
Date: 2026-12-01

## Context

Accounts give access to private financial information about friends: weights, trades, reasons, and (for the owner) amounts. The founder asked for two-factor authentication. Passwords are the main cause of account takeover (reuse, phishing, leaks), and the app is mobile-first.

## Options considered

- **Password + SMS code.** Familiar, but passwords get reused and phished, SMS is vulnerable to SIM-swap attacks, and SMS costs money per message.
- **Password + authenticator app (TOTP).** Strong second factor, but still carries all the password problems.
- **A hosted identity provider** (Clerk, Auth0…). Quick to set up, but user identities would live with a third party, often outside the EU, which conflicts with keeping data in our own EU database.
- **Passwordless, with two factors built into the app:**
  - a **passkey** (Face ID, fingerprint or device PIN), which is two factors by itself: the device you have plus the biometric or PIN only you know. It's also phishing-resistant, because it is bound to our domain;
  - **or** an **email magic link** followed by a **TOTP code** from an authenticator app.

## Decision

- **No passwords, ever.**
- Every sign-in is two-factor: **a passkey**, or **a magic link plus a TOTP code**.
- **Ten single-use recovery codes** are issued at sign-up, to be stored offline.
- **No SMS.**
- Authentication is implemented **inside our API** with established libraries (WebAuthn, TOTP), so identities stay in our EU-hosted database.
- Sessions live in `HttpOnly`, `Secure`, `SameSite` cookies on the same origin as the UI ([ADR-0004](0004-nextjs-ui-only-generated-api-client.md)).

## Consequences

- ✅ No password database to leak, nothing to reuse, and passkeys resist phishing.
- ✅ No per-message SMS cost, and no SIM-swap risk.
- ✅ Identity data never leaves our infrastructure.
- ➖ We own the security-critical auth code, so it needs thorough tests and careful review.
- ➖ Account recovery depends on users keeping their recovery codes. Losing every factor plus the codes means support work.
- ➖ Magic links need a transactional email provider.
