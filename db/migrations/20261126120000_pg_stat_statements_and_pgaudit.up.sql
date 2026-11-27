-- Enable query profiling (pg_stat_statements) and DDL/role auditing (pgaudit) when the
-- extensions are installed on the server. Checking pg_available_extensions keeps the migration
-- portable across both the hardened FacePay Postgres image (deploy/docker/postgres.Dockerfile)
-- and stock postgres:18.6-alpine test containers.
--
-- Both extensions need a superuser. In the secure profile the migrations run as the
-- non-superuser owner role facepay_migrator, and the bootstrap script
-- (deploy/postgres/init/lib/facepay-roles.sh) creates the extensions instead, so here they are
-- created only when the migrating role is a superuser.

DO $$
BEGIN
    IF NOT (SELECT rolsuper FROM pg_roles WHERE rolname = current_user) THEN
        RAISE NOTICE 'pg_stat_statements and pgaudit are left to the superuser bootstrap';
        RETURN;
    END IF;

    IF EXISTS (SELECT 1 FROM pg_available_extensions WHERE name = 'pg_stat_statements') THEN
        CREATE EXTENSION IF NOT EXISTS pg_stat_statements;
    END IF;

    IF EXISTS (SELECT 1 FROM pg_available_extensions WHERE name = 'pgaudit') THEN
        CREATE EXTENSION IF NOT EXISTS pgaudit;
    END IF;
END;
$$;
