-- Enable query profiling (pg_stat_statements) and DDL/role auditing (pgaudit) when the
-- extensions are installed on the server. Checking pg_available_extensions keeps the migration
-- portable across both the hardened FacePay Postgres image (deploy/docker/postgres.Dockerfile)
-- and stock postgres:18.6-alpine test containers.

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_available_extensions WHERE name = 'pg_stat_statements') THEN
        CREATE EXTENSION IF NOT EXISTS pg_stat_statements;
    END IF;

    IF EXISTS (SELECT 1 FROM pg_available_extensions WHERE name = 'pgaudit') THEN
        CREATE EXTENSION IF NOT EXISTS pgaudit;
    END IF;
END;
$$;
