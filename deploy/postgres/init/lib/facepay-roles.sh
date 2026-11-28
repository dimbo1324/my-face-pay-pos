# Creates the PostgreSQL roles of the secure profile (see the entry script for the details).
# Sourced by its entry script: the functions, then the main sequence.

facepay_roles_main() {
    set -eu

    (
        for name in MIGRATOR IDENTITY AUDIT GATEWAY PAYMENTS BACKUP MONITOR; do
            variable="FACEPAY_DB_${name}_PASSWORD"
            file=$(printenv "${variable}_FILE" || true)
            value=$(printenv "${variable}" || true)

            if [ -n "${file}" ]; then
                value=$(cat "${file}")
            fi

            if [ -z "${value}" ]; then
                echo "10-facepay-roles: ${variable} or ${variable}_FILE must be set" >&2
                exit 1
            fi

            export "${variable}=${value}"
        done

        psql -v ON_ERROR_STOP=1 --username "${POSTGRES_USER}" --dbname "${POSTGRES_DB}" <<'SQL'
SET log_min_error_statement = panic;
SET log_statement = 'none';
SET log_min_duration_statement = -1;
SET log_min_duration_sample = -1;
\getenv migrator_password FACEPAY_DB_MIGRATOR_PASSWORD
\getenv identity_password FACEPAY_DB_IDENTITY_PASSWORD
\getenv audit_password FACEPAY_DB_AUDIT_PASSWORD
\getenv gateway_password FACEPAY_DB_GATEWAY_PASSWORD
\getenv payments_password FACEPAY_DB_PAYMENTS_PASSWORD
\getenv backup_password FACEPAY_DB_BACKUP_PASSWORD
\getenv monitor_password FACEPAY_DB_MONITOR_PASSWORD

SELECT format('CREATE ROLE %I', role_name)
FROM (VALUES ('facepay_migrator'), ('facepay_identity'), ('facepay_audit'),
             ('facepay_gateway'), ('facepay_payments'), ('facepay_backup'),
             ('facepay_monitor')) AS roles (role_name)
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = role_name)
\gexec

ALTER ROLE facepay_migrator LOGIN PASSWORD :'migrator_password'
    NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE facepay_identity LOGIN PASSWORD :'identity_password'
    NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE facepay_audit LOGIN PASSWORD :'audit_password'
    NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE facepay_gateway LOGIN PASSWORD :'gateway_password'
    NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE facepay_payments LOGIN PASSWORD :'payments_password'
    NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;

-- The scheduled backups only read: pg_read_all_data is SELECT on every table, audit_events
-- included, and nothing else (no write, no DDL, no role of its own beyond connecting).
ALTER ROLE facepay_backup LOGIN PASSWORD :'backup_password'
    NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
GRANT pg_read_all_data TO facepay_backup;

-- The metrics exporter reads statistics and settings only: pg_monitor is pg_read_all_settings,
-- pg_read_all_stats and pg_stat_scan_tables, no table data and no write.
ALTER ROLE facepay_monitor LOGIN PASSWORD :'monitor_password'
    NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
GRANT pg_monitor TO facepay_monitor;

-- The migrator owns the database, so it can create the schema objects and owns every table
-- the migrations create; a service role can only connect.
SELECT format('ALTER DATABASE %I OWNER TO facepay_migrator', current_database()) \gexec
SELECT format('REVOKE ALL ON DATABASE %I FROM PUBLIC', current_database()) \gexec
SELECT format(
    'GRANT CONNECT ON DATABASE %I TO facepay_identity, facepay_audit, facepay_gateway, facepay_payments, facepay_backup, facepay_monitor',
    current_database()
) \gexec

-- Query profiling and DDL/role auditing need a superuser to install, so the bootstrap creates
-- them; the migration 20261126120000 skips them for the non-superuser migrator.
SELECT format('CREATE EXTENSION IF NOT EXISTS %I', name)
FROM pg_available_extensions
WHERE name IN ('pg_stat_statements', 'pgaudit')
  AND (name <> 'pgaudit' OR current_setting('shared_preload_libraries') LIKE '%pgaudit%')
\gexec

-- The tables exist only after the first migration, which grants the table privileges. When
-- the migration has already run, apply its grants to the roles that were just created.
SELECT 'SELECT facepay_grant_service_roles()'
WHERE to_regprocedure('facepay_grant_service_roles()') IS NOT NULL
\gexec
SQL
    )
}
