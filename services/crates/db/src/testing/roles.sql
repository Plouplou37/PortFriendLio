-- The three database roles, for THROWAWAY test clusters only (ADR-0025).
--
-- Production creates them from secret files when the Postgres volume is first
-- initialised (infra/postgres/initdb). Tests and `just sqlx-prepare` create them here,
-- with the fixed password 'pfl-test-only': never run this against a real database.
-- Idempotent and safe to run concurrently (several test binaries share one cluster).
DO $$
DECLARE
    role_spec text[];
BEGIN
    FOREACH role_spec SLICE 1 IN ARRAY ARRAY[
        ARRAY['pfl_migrator', 'BYPASSRLS'],
        ARRAY['pfl_api', 'NOBYPASSRLS'],
        ARRAY['pfl_worker', 'NOBYPASSRLS']
    ]
    LOOP
        BEGIN
            EXECUTE format(
                'CREATE ROLE %I LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION %s PASSWORD %L',
                role_spec[1], role_spec[2], 'pfl-test-only'
            );
        EXCEPTION WHEN duplicate_object OR unique_violation THEN
            NULL; -- created already, possibly by a concurrent test
        END;
    END LOOP;
END
$$;
