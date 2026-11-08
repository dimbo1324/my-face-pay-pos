DROP INDEX payments_reconcile_idx;

ALTER TABLE payments
    DROP COLUMN reconcile_given_up_at,
    DROP COLUMN reconcile_next_at,
    DROP COLUMN reconcile_attempts;
