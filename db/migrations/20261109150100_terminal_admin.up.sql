-- Terminal administration (stage S11). Until now a terminal was registered by a hand-written
-- INSERT as the database owner. The gateway's admin listener now registers, blocks, unblocks
-- and revokes terminals, so the gateway role gets exactly that on `terminals`, and the
-- database enforces the rules whoever writes:
--
--   * a terminal's identity never changes: id, tenant, certificate fingerprint and creation
--     time are immutable, and a row is never deleted;
--   * `revoked` is permanent: a revoked row accepts no update at all, so no one can bring a
--     lost or stolen terminal back, not even the table owner (who would have to disable the
--     trigger, which is visible);
--   * status moves only active <-> suspended, and either -> revoked. `suspended` is what the
--     API calls "blocked".
--
-- Grants are column-level and live in the grant function (replaced here, search_path pinned):
-- the gateway may INSERT only the four columns an operator chooses (status starts 'active' by
-- default, so it cannot register a terminal as anything else) and UPDATE only `status`. It
-- cannot touch can_enroll or the name of an existing terminal, and no role gets DELETE.

CREATE FUNCTION terminals_guard() RETURNS trigger
    LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'terminals rows are never deleted';
    END IF;

    IF OLD.status = 'revoked' THEN
        RAISE EXCEPTION 'a revoked terminal can never be changed';
    END IF;

    IF NEW.id IS DISTINCT FROM OLD.id
        OR NEW.tenant_id IS DISTINCT FROM OLD.tenant_id
        OR NEW.certificate_fingerprint IS DISTINCT FROM OLD.certificate_fingerprint
        OR NEW.created_at IS DISTINCT FROM OLD.created_at THEN
        RAISE EXCEPTION 'the identity of a terminal is immutable';
    END IF;

    IF NEW.status IS DISTINCT FROM OLD.status AND NOT (
        (OLD.status = 'active' AND NEW.status IN ('suspended', 'revoked'))
        OR (OLD.status = 'suspended' AND NEW.status IN ('active', 'revoked'))
    ) THEN
        RAISE EXCEPTION 'a terminal cannot move from % to %', OLD.status, NEW.status;
    END IF;

    RETURN NEW;
END;
$$;

CREATE TRIGGER terminals_guard
    BEFORE UPDATE OR DELETE ON terminals
    FOR EACH ROW EXECUTE FUNCTION terminals_guard();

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
        GRANT SELECT (id, tenant_id, name, certificate_fingerprint, status, can_enroll, created_at)
            ON terminals TO facepay_gateway;
        GRANT INSERT (tenant_id, name, certificate_fingerprint, can_enroll)
            ON terminals TO facepay_gateway;
        GRANT UPDATE (status) ON terminals TO facepay_gateway;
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
