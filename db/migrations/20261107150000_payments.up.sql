-- Payments by face: one row per sale the payment adapter has accepted.
--
-- The row is written as `pending` BEFORE the processor is asked, so a crash between the two
-- leaves evidence that a charge may exist. A `pending` or `unknown` row is never retried
-- blindly: it is resolved by asking the processor for its status. Money fields and the
-- identity of the request cannot be changed after insertion, and a row is never deleted.
-- Nothing here can hold an image, an embedding or a personal name.

CREATE TABLE payments (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL REFERENCES tenants (id),
    terminal_id uuid NOT NULL REFERENCES terminals (id),
    user_id uuid NOT NULL REFERENCES users (id),
    -- The terminal's request id; a retry reuses it.
    idempotency_key text NOT NULL
        CHECK (length(idempotency_key) BETWEEN 1 AND 64 AND idempotency_key ~ '^[A-Za-z0-9_-]+$'),
    -- SHA-256 of the request fields, lower-case hex: same key + other hash is a conflict.
    request_hash char(64) NOT NULL CHECK (request_hash ~ '^[0-9a-f]{64}$'),
    -- Minor units (cents). The amount comes from the terminal, never from identification.
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    currency text NOT NULL CHECK (currency IN ('UYU', 'USD')),
    merchant_reference text CHECK (merchant_reference IS NULL OR length(merchant_reference) <= 64),
    status text NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'approved', 'declined', 'unknown', 'void_unknown', 'voided')),
    reason text CHECK (reason IN (
        'insufficient_funds',
        'not_permitted',
        'limit_exceeded',
        'processor_unavailable',
        'invalid_request'
    )),
    processor_reference text CHECK (length(processor_reference) BETWEEN 1 AND 128),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    -- A reason exists exactly when the payment was declined.
    CHECK ((status = 'declined') = (reason IS NOT NULL)),
    UNIQUE (tenant_id, idempotency_key)
);

CREATE INDEX payments_terminal_idx ON payments (terminal_id, created_at DESC);
CREATE INDEX payments_unresolved_idx ON payments (created_at)
    WHERE status IN ('pending', 'unknown', 'void_unknown');

CREATE FUNCTION payments_guard() RETURNS trigger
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

CREATE TRIGGER payments_guard
    BEFORE UPDATE OR DELETE ON payments
    FOR EACH ROW EXECUTE FUNCTION payments_guard();
