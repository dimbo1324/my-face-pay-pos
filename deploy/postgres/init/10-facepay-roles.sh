#!/bin/sh
# Creates the PostgreSQL roles of the secure profile: one per service, the migration owner and the read-only backup role.
# The image entrypoint runs it once, when the data directory is first initialised, as the
# bootstrap superuser. It can also be run by hand against a running server:
#
#   docker compose exec postgres sh /docker-entrypoint-initdb.d/10-facepay-roles.sh
#
# Each password comes from FACEPAY_DB_<ROLE>_PASSWORD or, preferred, from the file named by
# FACEPAY_DB_<ROLE>_PASSWORD_FILE (a mounted secret). Passwords never appear on a command line
# or in this file. The table privileges are granted by the migration
# db/migrations/20261109100000_service_roles; run `SELECT facepay_grant_service_roles();`
# afterwards if the database was migrated before these roles existed.
#
# Statement logging is switched off for the session: `ALTER ROLE ... PASSWORD '<literal>'` is
# sent as SQL text, and a failing statement would otherwise be written to the server log,
# password included.
#
# Trust boundary: pg_hba.secure.conf has `local all all trust`, so anyone who can `exec` into
# this container is a PostgreSQL superuser without a password. `clientcert=verify-ca` on the
# network lines is optional and off by default.

set -eu

(
    for name in MIGRATOR IDENTITY AUDIT GATEWAY PAYMENTS BACKUP; do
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

SELECT format('CREATE ROLE %I', role_name)
FROM (VALUES ('facepay_migrator'), ('facepay_identity'), ('facepay_audit'),
             ('facepay_gateway'), ('facepay_payments'), ('facepay_backup')) AS roles (role_name)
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

-- The migrator owns the database, so it can create the schema objects and owns every table
-- the migrations create; a service role can only connect.
SELECT format('ALTER DATABASE %I OWNER TO facepay_migrator', current_database()) \gexec
SELECT format('REVOKE ALL ON DATABASE %I FROM PUBLIC', current_database()) \gexec
SELECT format(
    'GRANT CONNECT ON DATABASE %I TO facepay_identity, facepay_audit, facepay_gateway, facepay_payments, facepay_backup',
    current_database()
) \gexec

-- The tables exist only after the first migration, which grants the table privileges. When
-- the migration has already run, apply its grants to the roles that were just created.
SELECT 'SELECT facepay_grant_service_roles()'
WHERE to_regprocedure('facepay_grant_service_roles()') IS NOT NULL
\gexec
SQL
)
