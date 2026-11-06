-- Revocation and erasure are two steps: the template row is revoked in PostgreSQL, then its
-- vector is deleted from Qdrant. `vector_removed_at` records the second step, so a delete
-- that failed half way is found and repeated instead of leaving a vector behind.
--
-- Templates revoked before this column existed are assumed to have had their vectors removed
-- in the same operation, which is how that code behaved.

ALTER TABLE templates ADD COLUMN vector_removed_at timestamptz;

UPDATE templates SET vector_removed_at = revoked_at WHERE status = 'revoked';

ALTER TABLE templates ADD CONSTRAINT templates_vector_removed_only_when_revoked
    CHECK (vector_removed_at IS NULL OR status = 'revoked');

CREATE INDEX templates_pending_removal_idx ON templates (tenant_id, user_id)
    WHERE status = 'revoked' AND vector_removed_at IS NULL;
