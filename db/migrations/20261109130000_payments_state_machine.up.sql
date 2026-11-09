-- The payment state machine, enforced by the database as well as by the engine. The
-- `facepay_payments` role may insert any column and update `status`, so without this a
-- compromised adapter could insert a row already `approved` or move a `declined` payment
-- back to `approved`. The rules mirror `PaymentStatus::sources` in facepay-store:
--
--   pending      -> approved | declined | unknown
--   unknown      -> approved | declined
--   approved     -> void_unknown | voided
--   void_unknown -> voided | approved
--   declined, voided: final
--
-- A row starts as `pending` (BEFORE INSERT trigger). An update that leaves the status as it
-- is stays allowed: the reconciler's bookkeeping columns change without a status change.
-- Every protection of the previous `payments_guard` is kept: the identity and the money are
-- immutable and a row is never deleted.

CREATE FUNCTION payments_insert_guard() RETURNS trigger
    LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.status IS DISTINCT FROM 'pending' THEN
        RAISE EXCEPTION 'a payment starts as pending';
    END IF;

    RETURN NEW;
END;
$$;

CREATE TRIGGER payments_insert_guard
    BEFORE INSERT ON payments
    FOR EACH ROW EXECUTE FUNCTION payments_insert_guard();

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
