# ADR-0024: Server-side sessions with step-up re-authentication

Status: Accepted
Date: 2026-12-04

## Context

After a two-factor sign-in ([ADR-0006](0006-passwordless-two-factor-auth.md)), every later request needs proof that it comes from the same signed-in person. ADR-0006 says this proof lives in a secure cookie, but not what the cookie holds, how long it lasts, or how to take it back.

Taking it back matters. The [threat model](../THREAT_MODEL.md#3-who-attacks-ranked-by-likelihood) ranks **a stolen phone or a leaked session** as threat #4: the owner must be able to cut that device off at once, from another one. And someone holding an unlocked phone for a few minutes must not be able to turn that moment into permanent access, for example by adding their own passkey.

Cookies also bring **CSRF** (cross-site request forgery): the browser attaches cookies automatically, so a malicious page could try to make a signed-in browser post a request to our API.

## Options considered

- **A signed, self-contained token (JWT).** It works like a **festival wristband**: the gate checks it without calling anyone, but it can't be taken back before it expires. Revoking one needs either a server-side deny list, which brings back the database lookup the wristband was meant to avoid, or very short lifetimes plus refresh tokens, which add moving parts. Its main benefit, no shared state between many servers, doesn't apply to one API and one database.
- **A server-side session.** It works like a **cloakroom ticket**: the ticket is only a number, and the list of valid tickets lives in the database. Revoking means crossing the number off the list. It costs one indexed lookup per request.
- **Where the token lives:** browser storage read by JavaScript, or an `HttpOnly` cookie that scripts can't read. A script injected through an XSS bug can read browser storage, but not an `HttpOnly` cookie.
- **CSRF defence:** an anti-CSRF token in every form and request, or `SameSite=Strict` cookies plus an Origin check. Modern browsers support both of the latter, and they need no extra state or plumbing in the generated client.

## Decision

- **Server-side sessions.** At each sign-in the API creates a new session with an opaque **256-bit random token**, never reusing one from before sign-in, so an attacker can't plant a session in advance (session fixation).
- The token travels in a cookie named **`__Host-pfl_session`** with `HttpOnly`, `Secure`, `SameSite=Strict` and `Path=/`. The `__Host-` prefix makes the browser reject the cookie unless it is secure, scoped to the whole site, and bound to our exact host, so another subdomain can't set or overwrite it.
- **Only the token's SHA-256 hash is stored** in Postgres. A leaked database or backup holds no usable session. A fast hash is enough here, because a 256-bit random token can't be guessed, unlike a password.
- **Lifetimes:** a session ends **30 days** after sign-in whatever happens (absolute lifetime), or after **7 days** without use (idle timeout).
- **Revocation:** users see their active sessions (device, last use) and can end any one of them, or **"Log out all my devices"** at once. Logging out deletes the session on the server, not just the cookie. Revoking a session also closes its open WebSocket connections ([ADR-0017](0017-realtime-websocket-listen-notify.md)).
- **Step-up re-authentication:** sensitive actions require the user to have re-authenticated (passkey or TOTP code) **within the last 10 minutes**. For now these are **adding a passkey, regenerating recovery codes and deleting the account**. Any later action that would let a thief keep access or destroy data joins this list.
- **CSRF:** two independent defences. `SameSite=Strict` stops the browser from sending the cookie on requests started by another site. On top of that, **every state-changing request is refused unless its `Origin` header is our own origin**, and the WebSocket handshake is checked the same way. No separate CSRF token is needed.
- Session tokens never appear in URLs or logs ([ADR-0018](0018-observability-opentelemetry.md)).

## Consequences

- ✅ A stolen phone is cut off as soon as its owner ends that session or logs out everywhere, from any other device.
- ✅ A database leak reveals no usable sessions, and injected scripts can't read the cookie.
- ✅ Someone holding an unlocked phone can't add their own passkey or take the recovery codes without the owner's face, fingerprint, device PIN or authenticator app, so a moment of access doesn't become permanent.
- ✅ Simpler than JWTs: no signing keys to rotate and no refresh-token dance.
- ➖ One database read per authenticated request. It's an indexed lookup, negligible at our scale.
- ➖ Expired sessions pile up and need a periodic clean-up job in the worker.
- ➖ With `SameSite=Strict`, a link opened from another site (an email, a chat app) loads the first page without the cookie. The page's own API calls then carry it, so the UI must not conclude "signed out" from that first page load alone.
- ➖ Until a stolen session is revoked, its holder can still read what the user can see. Step-up only protects the actions on the list, and a session stays valid for up to 30 days on a device.
- ➖ Re-authentication adds a step to rare actions. That friction is deliberate.
