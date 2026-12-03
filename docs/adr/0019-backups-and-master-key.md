# ADR-0019: Backups, recovery targets and master-key safekeeping

Status: Accepted
Date: 2026-12-01

## Context

All of PortFriendLio's state lives in one Postgres database ([ADR-0005](0005-postgresql.md)): the ledger ([ADR-0009](0009-ledger-and-projections.md)), circles, discussions. For now it runs on a single personal computer ([ADR-0013](0013-local-first-deployment-dev-prod-parity.md)). Disks fail, laptops get stolen, and a bad migration can corrupt data.

Two numbers frame any backup strategy:

- **RPO (Recovery Point Objective):** how much data we accept to lose, measured in time.
- **RTO (Recovery Time Objective):** how long it may take to get the service back.

There's also a twist from [ADR-0007](0007-app-level-envelope-encryption.md): every amount is encrypted with keys protected by a **master key** stored outside the database. A backup without that key is unreadable for amounts.

## Options considered

- **No backups, or manual copies.** Unacceptable: one disk failure loses everyone's history.
- **Continuous archiving** (WAL streaming, point-in-time recovery). Near-zero data loss, but more moving parts than a pilot needs.
- **Nightly logical dumps** (`pg_dump`), encrypted and copied off the machine. Simple, well understood and portable, with up to one day of loss.

## Decision

- **RPO = 24 hours. RTO = 1 hour.**
- **Every night**, an automated job takes a `pg_dump`, **encrypts it**, and **copies it off the machine** (an external drive or cloud storage). A backup stored on the same disk as the database isn't a backup.
- **Retention:** 7 daily + 4 weekly backups. Older ones are deleted automatically.
- **Automated restore test** on a schedule: the latest backup is restored into a throwaway database, and basic checks run (row counts, ledger replay produces the same positions). A backup that has never been restored is a hope, not a backup.
- **The master key** is backed up **separately, in a password manager**, never next to the backups or in the repo. Whoever gets the backups alone can't read amounts. Whoever loses the key loses the amounts.
- A short **recovery runbook** in the docs describes the restore steps, so the 1-hour RTO is achievable under stress.

## Consequences

- ✅ At most one day of data at risk, with a tested way back within an hour.
- ✅ Stolen or leaked backups don't expose amounts. They're encrypted twice: the dump itself, and the amounts inside it ([ADR-0007](0007-app-level-envelope-encryption.md)).
- ✅ Crypto-shredding still works: a deleted user's data key is gone, so their amounts stay unreadable even in old backups until those backups expire.
- ➖ **Losing the master key means losing every amount, forever, even from backups.** Its safekeeping is a critical operational duty.
- ➖ Up to 24 hours of activity can be lost in a disaster. That's acceptable for the pilot; point-in-time recovery can come later.
- ➖ The restore test and off-machine copy add some setup and a small storage cost.
