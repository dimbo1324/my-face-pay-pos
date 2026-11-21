DROP INDEX payments_stuck_idx;

CREATE INDEX payments_unresolved_idx ON payments (created_at)
    WHERE status IN ('pending', 'unknown', 'void_unknown');
