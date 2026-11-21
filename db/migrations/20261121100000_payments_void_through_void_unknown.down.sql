-- Restores the trigger of 20261116120000, which also allows `approved -> voided`.

CREATE OR REPLACE FUNCTION payments_guard() RETURNS trigger
    LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'payments rows are never deleted';
    END IF;

    IF NEW.id IS DISTINCT FROM OLD.id
        OR NEW.tenant_id IS DISTINCT FROM OLD.tenant_id
        OR NEW.terminal_id IS DISTINCT FROM OLD.terminal_id
        OR NEW.user_id IS DISTINCT FROM OLD.user_id
        OR NEW.idempotency_key IS DISTINCT FROM OLD.idempotency_key
        OR NEW.request_hash IS DISTINCT FROM OLD.request_hash
        OR NEW.amount_minor IS DISTINCT FROM OLD.amount_minor
        OR NEW.currency IS DISTINCT FROM OLD.currency
        OR NEW.merchant_reference IS DISTINCT FROM OLD.merchant_reference
        OR NEW.stan IS DISTINCT FROM OLD.stan
        OR NEW.transmitted_at IS DISTINCT FROM OLD.transmitted_at
        OR NEW.created_at IS DISTINCT FROM OLD.created_at THEN
        RAISE EXCEPTION 'the identity and the money of a payment are immutable';
    END IF;

    IF NEW.status IS DISTINCT FROM OLD.status AND NOT (
        (OLD.status = 'pending' AND NEW.status IN ('approved', 'declined', 'unknown'))
        OR (OLD.status = 'unknown' AND NEW.status IN ('approved', 'declined'))
        OR (OLD.status = 'approved' AND NEW.status IN ('void_unknown', 'voided'))
        OR (OLD.status = 'void_unknown' AND NEW.status IN ('voided', 'approved'))
    ) THEN
        RAISE EXCEPTION 'a payment cannot move from % to %', OLD.status, NEW.status;
    END IF;

    RETURN NEW;
END;
$$;
