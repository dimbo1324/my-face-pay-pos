-- One PostgreSQL role per service, each with the least privilege its queries need.
--
-- Roles are cluster-level objects and hold passwords, so this migration never creates them:
-- `deploy/postgres/init/10-facepay-roles.sh` does, from environment variables or secret
-- files. The grants live here, in `facepay_grant_service_roles()`, which skips a role that
-- does not exist. A development or test database therefore migrates unchanged on a plain
-- superuser connection, and a database whose roles are created later (or recreated) runs
--
--     SELECT facepay_grant_service_roles();
--
-- as the table owner. A migration that adds a table or a column a service uses replaces the
-- function (CREATE OR REPLACE) and calls it again.
--
--   facepay_migrator   owns the database and every table; applies migrations; not a service.
--   facepay_identity   identity-service: tenants, users, templates.
--   facepay_audit      audit-service: appends to audit_events, nothing else, cannot read it.
--   facepay_gateway    gateway: reads terminals and users, keeps the bank-channel link tables.
--   facepay_payments   payment-adapter: payments only; money and identity columns are not
--                      updatable (the payments_guard trigger enforces the same, this is the
--                      second line).
--
-- Foreign keys are checked with the privileges of the table owner, so a service needs no
-- access to a table it only references. No role gets DELETE on users, templates, terminals,
-- tenants, audit_events or payments, nor TRUNCATE, REFERENCES, TRIGGER or any DDL.

CREATE FUNCTION facepay_grant_service_roles() RETURNS void
    LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT FROM pg_roles WHERE rolname = 'facepay_identity') THEN
        GRANT SELECT ON tenants TO facepay_identity;
        GRANT SELECT, INSERT ON users TO facepay_identity;
        GRANT UPDATE (status, display_name, erased_at) ON users TO facepay_identity;
        GRANT SELECT, INSERT ON templates TO facepay_identity;
        GRANT UPDATE (status, revoked_at, vector_removed_at) ON templates TO facepay_identity;
    END IF;

    IF EXISTS (SELECT FROM pg_roles WHERE rolname = 'facepay_audit') THEN
        GRANT INSERT ON audit_events TO facepay_audit;
    END IF;

    IF EXISTS (SELECT FROM pg_roles WHERE rolname = 'facepay_gateway') THEN
        GRANT SELECT (id, tenant_id, certificate_fingerprint, status, can_enroll)
            ON terminals TO facepay_gateway;
        GRANT SELECT (id, tenant_id, status, created_by_terminal) ON users TO facepay_gateway;
        GRANT SELECT, INSERT, DELETE ON bank_customers TO facepay_gateway;
        GRANT SELECT, INSERT ON consents TO facepay_gateway;
    END IF;

    IF EXISTS (SELECT FROM pg_roles WHERE rolname = 'facepay_payments') THEN
        GRANT SELECT, INSERT ON payments TO facepay_payments;
        GRANT UPDATE (status, reason, processor_reference, updated_at)
            ON payments TO facepay_payments;
    END IF;
END;
$$;

REVOKE ALL ON FUNCTION facepay_grant_service_roles() FROM PUBLIC;

SELECT facepay_grant_service_roles();
