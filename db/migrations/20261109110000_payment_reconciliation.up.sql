-- Bookkeeping for the payment reconciler, which asks the processor about payments left
-- `pending`, `unknown` or `void_unknown`. These columns only record how often and when a
-- payment was looked at; they never decide an outcome. The identity and money fields stay
-- immutable (the `payments_guard` trigger is unchanged) and rows are still never deleted.
--
-- reconcile_attempts      status queries started by the reconciler for the current status
-- reconcile_next_at       the earliest moment of the next attempt; doubles as the lease that
--                         keeps two adapter instances off the same payment
-- reconcile_given_up_at   set once the attempts or the age ran out; the payment keeps its
--                         uncertain status and waits for an operator

ALTER TABLE payments
    ADD COLUMN reconcile_attempts integer NOT NULL DEFAULT 0 CHECK (reconcile_attempts >= 0),
    ADD COLUMN reconcile_next_at timestamptz,
    ADD COLUMN reconcile_given_up_at timestamptz;

CREATE INDEX payments_reconcile_idx ON payments (updated_at)
    WHERE status IN ('pending', 'unknown', 'void_unknown') AND reconcile_given_up_at IS NULL;
