-- The payment reconciler (20261109110000) writes three bookkeeping columns on `payments`
-- through the payment-adapter's own role. That role may update only the columns it is
-- granted, so the grant function of 20261109100000 is replaced with one that includes them.
-- The money and identity columns stay out of reach; the `payments_guard` trigger is the
-- first line and this is the second. The function pins its `search_path`, so a schema a caller
-- controls cannot shadow the tables it grants on.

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

SELECT facepay_grant_service_roles();
