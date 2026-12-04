# `infra/secrets/`

Local secrets for Docker Compose, one file per secret: `<name>.txt`. Everything in this directory except this README is git-ignored. **Never commit a secret**, never paste one into an issue, a log or a chat.

## Create them

```bash
just gen-secrets        # or: bash infra/scripts/gen-secrets.sh
```

The script creates only the files that are missing, with strong random values (no trailing newline), and never overwrites an existing one. `just up`, `just dev-db` and `just check-infra` run it for you. To rotate a secret, follow [RUNBOOK → Rotate a secret](../../docs/RUNBOOK.md#rotate-a-secret): deleting a file and regenerating it is **not** always safe.

## What each file is

Compose mounts each file read-only at `/run/secrets/<name>`, only into the services listed. The apps read it through `<VAR>_FILE` and trim trailing whitespace ([SERVICE_CONTRACTS §3](../../docs/SERVICE_CONTRACTS.md#3-configuration)).

| File | Format | Mounted into | If you replace it |
|---|---|---|---|
| `master_key.txt` | Base64 of 32 random bytes (44 chars) | api, worker | **Never.** It unwraps every per-user data key: a new key makes every encrypted amount unreadable ([ADR-0019](../../docs/adr/0019-backups-and-master-key.md)). |
| `internal_token.txt` | 64 hex chars | api, importer | Safe: restart api and importer. |
| `db_password.txt` | 64 hex chars (URL-safe) | postgres | Postgres reads it only when its volume is first created: change the role's password too, or reset the database. |
| `database_url.txt` | `postgres://portfriendlio:<db_password>@postgres:5432/portfriendlio` | api, worker | Always rebuilt from `db_password.txt`; the script refuses to create one without the other. |
| `anthropic_api_key.txt` | The provider's API key, or **empty** | importer | Empty = AI file reading disabled ([ADR-0021](../../docs/adr/0021-ai-file-reading-claude-opt-in.md)). Paste a key without a trailing newline, then restart the importer. |

## Back up the master key

Copy the content of `master_key.txt` into your password manager as soon as it exists. Losing it loses every encrypted amount, including the ones in database backups. Keep it apart from those backups: whoever holds both can read every amount.

## Permissions

- **Directory `700`**: only your user can list or open the files on the host.
- **Files `644`**: Compose secrets are bind mounts, so a container sees the host file's owner and mode. The services read them as non-root users that don't own the file (uid 10001 for the apps, 999 for Postgres), so the files must be world-readable. The directory is what keeps other host users out.
- On Windows the modes are approximate (NTFS has no Unix permissions): the protection is your user profile's ACLs. Keep the repository **outside OneDrive** or any other synced folder, or these files get uploaded to the cloud.
