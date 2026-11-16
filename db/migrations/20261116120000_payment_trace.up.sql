-- What identifies a payment's message at the processor, fixed before the message is sent.
--
-- An ISO 8583 reversal is built from the trace number (field 11) and the transmission time of
-- the original message. When an answer never comes back, those two values exist nowhere else,
-- so they are written in the same INSERT as the `pending` row. Both columns are nullable:
-- the JSON stand needs neither, and a row written before this migration has none.
-- They are immutable like the rest of the identity of a payment.

ALTER TABLE payments
    ADD COLUMN stan integer CHECK (stan BETWEEN 1 AND 999999),
    ADD COLUMN transmitted_at timestamptz,
    ADD CONSTRAINT payments_trace_whole CHECK ((stan IS NULL) = (transmitted_at IS NULL));

-- Trace numbers cycle through 1 to 999999 (six digits, never zero). One sequence for every
-- instance of the adapter, so no two of them send the same number.
CREATE SEQUENCE payment_stan_seq AS bigint MINVALUE 1 MAXVALUE 999999 START 1 CYCLE;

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

-- The payment adapter draws the numbers. Its INSERT on `payments` is table-wide and covers the
-- new columns; its UPDATE grant is a column list, which still leaves the trace out of reach.
DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_roles WHERE rolname = 'facepay_payments') THEN
        GRANT USAGE ON SEQUENCE payment_stan_seq TO facepay_payments;
    END IF;
END;
$$;
