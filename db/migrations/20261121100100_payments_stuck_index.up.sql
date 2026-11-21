-- `payments_unresolved_idx` (20261107150000) orders the uncertain payments by `created_at`, but
-- nothing reads them in that order: the reconciler and the stuck-payment monitor measure from
-- `updated_at`, the moment a payment entered its current status. The reconciler's claim and
-- give-up already use `payments_reconcile_idx`, which leaves given-up payments out; the monitor
-- counts given-up payments too, so it needs an index without that condition. This one has the
-- same predicate as the monitor's query, so the count reads only the uncertain payments past
-- the moment instead of the whole table.

DROP INDEX payments_unresolved_idx;

CREATE INDEX payments_stuck_idx ON payments (updated_at)
    WHERE status IN ('pending', 'unknown', 'void_unknown');
