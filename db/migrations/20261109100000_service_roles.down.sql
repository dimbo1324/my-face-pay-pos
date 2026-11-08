-- Takes back every table privilege of the service roles and removes the grant function. The
-- roles themselves are left alone: they belong to the cluster and are dropped by the operator.

DO $$
DECLARE
    service_role text;
BEGIN
    FOREACH service_role IN ARRAY ARRAY[
        'facepay_identity',
        'facepay_audit',
        'facepay_gateway',
        'facepay_payments'
    ] LOOP
        IF EXISTS (SELECT FROM pg_roles WHERE rolname = service_role) THEN
            EXECUTE format('REVOKE ALL ON ALL TABLES IN SCHEMA public FROM %I', service_role);
        END IF;
    END LOOP;
END;
$$;

DROP FUNCTION facepay_grant_service_roles();
