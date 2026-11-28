#!/bin/sh
# -----------
# entry point
# -----------
# Creates the PostgreSQL roles of the secure profile: one per service, the migration owner, the read-only backup role and the monitoring role.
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

. /docker-entrypoint-initdb.d/lib/facepay-roles.sh
facepay_roles_main "$@"
