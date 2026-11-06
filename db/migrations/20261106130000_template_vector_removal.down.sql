DROP INDEX templates_pending_removal_idx;
ALTER TABLE templates DROP CONSTRAINT templates_vector_removed_only_when_revoked;
ALTER TABLE templates DROP COLUMN vector_removed_at;
