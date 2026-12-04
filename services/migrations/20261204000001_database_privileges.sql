-- Least privilege at the database and schema level (ADR-0025).
--
-- Three roles exist before this runs. They are created outside the migrations, because
-- they are cluster-wide and carry passwords: by infra/postgres/initdb in Compose, and by
-- the test helpers (pfl_db::testing) in tests.
--
--   pfl_migrator  owns the database, the schema and every object below; runs migrations
--                 (the one-shot `migrate` job) and nothing else. BYPASSRLS, so data
--                 migrations and the SECURITY DEFINER functions it owns see every row.
--   pfl_api       serves requests. NOBYPASSRLS, owns nothing, gets explicit grants only.
--   pfl_worker    runs outbox jobs. Same restrictions, its own grants.
--
-- Every later migration grants each table's rights explicitly. Nothing is granted by
-- default.

-- Only the service roles may connect (the owner always can), and nobody may create
-- temporary tables: a temporary table could shadow a real one in an unqualified query.
DO $$
BEGIN
    EXECUTE format('REVOKE ALL ON DATABASE %I FROM PUBLIC', current_database());
    EXECUTE format('GRANT CONNECT ON DATABASE %I TO pfl_api, pfl_worker', current_database());
END
$$;

-- The services may resolve names in the schema, never create objects in it.
REVOKE ALL ON SCHEMA public FROM PUBLIC;
GRANT USAGE ON SCHEMA public TO pfl_api, pfl_worker;

-- PostgreSQL lets PUBLIC execute every new function by default. Ours are granted one by
-- one instead, above all the SECURITY DEFINER ones, which are openings in the RLS wall.
ALTER DEFAULT PRIVILEGES REVOKE EXECUTE ON FUNCTIONS FROM PUBLIC;

-- The user a transaction acts for, as set by the services with
-- `SELECT set_config('app.user_id', $1, true)` (transaction-local, so a pooled
-- connection never carries one user's identity into the next request).
--
-- NULL when unset, so every policy comparing against it matches no row: no user, no
-- data. `nullif` matters: once a transaction-local setting has been used on a
-- connection, later transactions see '' instead of NULL.
CREATE FUNCTION app_current_user_id() RETURNS uuid
    LANGUAGE sql STABLE PARALLEL SAFE
    RETURN nullif(current_setting('app.user_id', true), '')::uuid;

COMMENT ON FUNCTION app_current_user_id() IS
    'The user the current transaction acts for (app.user_id), or NULL. Every RLS policy keys on it.';

GRANT EXECUTE ON FUNCTION app_current_user_id() TO pfl_api, pfl_worker;

-- The latest successfully applied migration, so the api can report on /api/health/ready
-- whether the schema matches the migrations compiled into its binary. SECURITY DEFINER:
-- the services get no rights on the migration bookkeeping table itself.
CREATE FUNCTION app_schema_version() RETURNS bigint
    LANGUAGE sql STABLE SECURITY DEFINER
    SET search_path = pg_catalog, public, pg_temp
    RETURN (SELECT max(version) FROM public._sqlx_migrations WHERE success);

GRANT EXECUTE ON FUNCTION app_schema_version() TO pfl_api, pfl_worker;
