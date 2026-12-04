#!/usr/bin/env bash
# Create the application roles (ADR-0025): pfl_migrator owns the database and is
# the only one that changes the schema, pfl_api and pfl_worker own nothing. The
# bootstrap superuser (POSTGRES_USER) stays inside this container.
#
# The postgres image runs /docker-entrypoint-initdb.d/* only when it initialises
# an EMPTY data directory: this script never runs against an existing volume.
# A volume created before it needs `just nuke` then `just up` (docs/RUNBOOK.md).
#
# Table grants, CONNECT on the database and row-level security belong to the
# migrations (services/migrations), not to this script.
#
# Passwords come from the files named by PFL_{MIGRATOR,API,WORKER}_PASSWORD_FILE.
# They never appear on a command line or in a log: they reach psql through its
# environment, and psql turns them into quoted SQL literals itself (\getenv).
#
# The entrypoint executes this file when it is executable and sources it
# otherwise, so everything runs in a subshell: no `exit` or `set` leaks into the
# entrypoint, and a failure still stops the initialisation.

pfl_create_app_roles() (
  # Never trace: an assignment below holds a password.
  { set +x; } 2>/dev/null
  set -euo pipefail

  # read_password <env var holding the file path>: print the file's content,
  # trailing whitespace trimmed like the apps do (SERVICE_CONTRACTS §3).
  read_password() {
    local file_var="$1" file value
    file="${!file_var:-}"
    if [ -z "$file" ]; then
      echo "10-app-roles.sh: $file_var is not set" >&2
      return 1
    fi
    if [ ! -r "$file" ]; then
      echo "10-app-roles.sh: $file_var: cannot read $file" >&2
      return 1
    fi
    value="$(<"$file")"
    value="${value%"${value##*[![:space:]]}"}"
    if [ -z "$value" ]; then
      echo "10-app-roles.sh: $file_var: $file is empty" >&2
      return 1
    fi
    printf '%s' "$value"
  }

  local migrator_password api_password worker_password
  migrator_password="$(read_password PFL_MIGRATOR_PASSWORD_FILE)"
  api_password="$(read_password PFL_API_PASSWORD_FILE)"
  worker_password="$(read_password PFL_WORKER_PASSWORD_FILE)"

  # Same connection as the entrypoint's own psql calls: the temporary server,
  # on the Unix socket only.
  PGHOST='' PGHOSTADDR='' \
    PFL_DB_NAME="$POSTGRES_DB" \
    PFL_MIGRATOR_PASSWORD="$migrator_password" \
    PFL_API_PASSWORD="$api_password" \
    PFL_WORKER_PASSWORD="$worker_password" \
    psql -v ON_ERROR_STOP=1 --no-psqlrc --no-password \
      --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" <<'SQL'
-- Errors without the statement text: it holds the passwords.
\set VERBOSITY terse
SET log_statement = 'none';
SET log_min_error_statement = 'panic';

\getenv db_name PFL_DB_NAME
\getenv migrator_password PFL_MIGRATOR_PASSWORD
\getenv api_password PFL_API_PASSWORD
\getenv worker_password PFL_WORKER_PASSWORD

BEGIN;

-- Runs the migrations (the one-shot `migrate` job). BYPASSRLS: migrations may
-- rewrite rows of every user.
CREATE ROLE pfl_migrator LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION
  BYPASSRLS CONNECTION LIMIT 5 PASSWORD :'migrator_password';

-- The api and the worker: bound by row-level security, own nothing.
CREATE ROLE pfl_api LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION
  NOBYPASSRLS CONNECTION LIMIT 30 PASSWORD :'api_password';
CREATE ROLE pfl_worker LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION
  NOBYPASSRLS CONNECTION LIMIT 30 PASSWORD :'worker_password';

-- The public schema is owned by pg_database_owner, so it follows.
ALTER DATABASE :"db_name" OWNER TO pfl_migrator;

COMMIT;
SQL
  echo "10-app-roles.sh: created roles pfl_migrator, pfl_api, pfl_worker"
)

pfl_create_app_roles
