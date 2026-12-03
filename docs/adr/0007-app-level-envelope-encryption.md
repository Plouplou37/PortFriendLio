# ADR-0007: Application-level envelope encryption of amounts

Status: Accepted
Date: 2026-12-01

## Context

The product's core promise is **"weights, never amounts"**: friends see percentages, never euros or share counts. The platform still has to store amounts (quantities, prices, cash, follow budgets) to compute weights, performance and suggested orders.

The question is what happens if a **copy of the database** leaks: a stolen backup, a hosting incident, an SQL injection bug.

## Options considered

- **(a) Disk encryption only.** Every host provides it. It protects against a stolen disk but not against a database dump, where every amount is readable.
- **(b) Application-level encryption.** The API encrypts each amount before writing it, with keys kept **outside** the database. A dump shows ciphertext.
- **(c) Zero-knowledge.** The server never sees amounts and everything is computed on the device. Rejected at product level, because it breaks server-side performance, suggestions and imports.

## Decision

We use **(b) with envelope encryption**:

1. Each user has their own **data key**, used to encrypt that user's amounts with authenticated encryption (AES-GCM).
2. Each data key is itself encrypted ("wrapped") by a **master key** that never lives in the database or the repo. It is a server secret, injected through configuration.
3. Weights and other values that friends may see anyway are stored in clear.
4. When a user deletes their account, their data key is destroyed. That is **crypto-shredding**: their amounts become unreadable forever, *including in old backups*. It makes the GDPR right to erasure real.

An analogy: the database is a filing cabinet. Every amount is written in a secret code, and the key to the code is kept elsewhere, so a photocopy of the cabinet is useless.

## Consequences

- ✅ A leaked database or backup does not reveal anyone's amounts.
- ✅ Account deletion is irreversible, backups included.
- ✅ It's a strong, explainable security property for a public showcase.
- ➖ **No SQL arithmetic on amounts** (no `SUM()`, no filtering by value). All money math happens in Rust ([ADR-0008](0008-exact-decimal-money.md)).
- ➖ **Losing the master key loses every amount, permanently, backups included.** The key must be backed up separately, in a password manager ([ADR-0019](0019-backups-and-master-key.md)).
- ➖ Whoever operates the server holds the master key and could technically decrypt amounts. This is accepted and stated honestly in the privacy policy ([ADR-0020](0020-threat-model-and-authorization.md), [threat model](../THREAT_MODEL.md)).
- ➖ Key rotation needs a re-wrapping procedure, which is cheap because only the data keys are re-encrypted.
