DROP TRIGGER payments_insert_guard ON payments;
DROP FUNCTION payments_insert_guard();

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
        OR NEW.created_at IS DISTINCT FROM OLD.created_at THEN
        RAISE EXCEPTION 'the identity and the money of a payment are immutable';
    END IF;

    RETURN NEW;
END;
$$;
