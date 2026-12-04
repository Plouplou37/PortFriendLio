#!/usr/bin/env bash
# Generate the local Docker Compose secrets in infra/secrets/<name>.txt.
#
#   bash infra/scripts/gen-secrets.sh [secrets-dir]      (or: just gen-secrets)
#
# - Never overwrites: an existing file is kept as is, only missing ones are created.
#   It is safe to run again (CI runs it on every end-to-end job).
# - Works in Git Bash on Windows and on Linux/macOS: uses openssl when present,
#   /dev/urandom otherwise.
# - Values are written without a trailing newline and never printed.
#
# See infra/secrets/README.md for what each secret is for.
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
secrets_dir="${1:-$script_dir/../secrets}"

umask 077
mkdir -p "$secrets_dir"
secrets_dir="$(cd "$secrets_dir" && pwd)"
# The directory protects the files on the host. The files themselves must be
# readable by the (non-root, arbitrary uid) container users they are mounted into.
chmod 700 "$secrets_dir" 2>/dev/null || true

# Line endings are stripped with `tr -d ' \r\n'`: the openssl shipped with Git
# for Windows ends its output with CRLF.

# Random bytes, hex-encoded: URL-safe, so it can go straight into a database URL.
rand_hex() {
  if command -v openssl >/dev/null 2>&1; then
    openssl rand -hex "$1" | tr -d ' \r\n'
  else
    od -An -v -tx1 -N "$1" /dev/urandom | tr -d ' \r\n'
  fi
}

# Random bytes, standard base64 with padding (the master key format).
rand_base64() {
  if command -v openssl >/dev/null 2>&1; then
    openssl rand -base64 "$1" | tr -d ' \r\n'
  else
    head -c "$1" /dev/urandom | base64 | tr -d ' \r\n'
  fi
}

path_of() { printf '%s/%s.txt' "$secrets_dir" "$1"; }

# write_secret <name> <value>: create the file atomically, unless it exists.
write_secret() {
  local name="$1" value="$2" target tmp
  target="$(path_of "$name")"
  if [ -e "$target" ]; then
    echo "  kept     $name.txt (already exists)"
    return 0
  fi
  tmp="$(mktemp "$secrets_dir/.$name.XXXXXX")"
  printf '%s' "$value" >"$tmp"
  chmod 644 "$tmp" 2>/dev/null || true
  mv "$tmp" "$target"
  echo "  created  $name.txt"
}

# The application's database roles (ADR-0025). Each <role>_database_url embeds
# <role>_db_password.
roles=(migrator api worker)

# Refuse to create a new password that would not match an existing URL. Checked
# for every role before anything is written.
missing_pair=0
for role in "${roles[@]}"; do
  if [ ! -e "$(path_of "${role}_db_password")" ] && [ -e "$(path_of "${role}_database_url")" ]; then
    echo "error: ${role}_database_url.txt exists but ${role}_db_password.txt does not." >&2
    echo "       Restore ${role}_db_password.txt, or delete ${role}_database_url.txt too and then set the" >&2
    echo "       new password on the role (docs/RUNBOOK.md, Rotate a secret)." >&2
    missing_pair=1
  fi
done
[ "$missing_pair" -eq 0 ] || exit 1

echo "Secrets in $secrets_dir:"
write_secret master_key "$(rand_base64 32)"
write_secret internal_token "$(rand_hex 32)"
# The bootstrap superuser: used by the postgres container only.
write_secret db_password "$(rand_hex 32)"
for role in "${roles[@]}"; do
  write_secret "${role}_db_password" "$(rand_hex 32)"
  password="$(cat "$(path_of "${role}_db_password")")"
  write_secret "${role}_database_url" "postgres://pfl_${role}:${password}@postgres:5432/portfriendlio"
done
unset password
# Optional: AI file reading stays disabled while this file is empty.
write_secret anthropic_api_key ""

# Replaced by the per-role URLs above. Never deleted here: it is your file.
if [ -e "$(path_of database_url)" ]; then
  echo "  unused   database_url.txt (replaced by the per-role URLs; you can delete it)"
fi

echo "Done. Back up master_key.txt in your password manager: without it, encrypted amounts are lost (ADR-0019)."
