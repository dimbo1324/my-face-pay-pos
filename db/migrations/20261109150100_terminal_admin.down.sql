-- Takes the terminal administration grants back from the gateway role, drops the guard and
-- restores the grant function of 20261109120000.

DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_roles WHERE rolname = 'facepay_gateway') THEN
        REVOKE INSERT (tenant_id, name, certificate_fingerprint, can_enroll)
            ON terminals FROM facepay_gateway;
        REVOKE UPDATE (status) ON terminals FROM facepay_gateway;
        REVOKE SELECT (name, created_at) ON terminals FROM facepay_gateway;
    END IF;
END;
$$;

DROP TRIGGER terminals_guard ON terminals;

DROP FUNCTION terminals_guard();

CREATE OR REPLACE FUNCTION facepay_grant_service_roles() RETURNS void
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public AS $$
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
        GRANT UPDATE (
            status,
            reason,
            processor_reference,
            updated_at,
            reconcile_attempts,
            reconcile_next_at,
            reconcile_given_up_at
        ) ON payments TO facepay_payments;
    END IF;
END;
$$;
