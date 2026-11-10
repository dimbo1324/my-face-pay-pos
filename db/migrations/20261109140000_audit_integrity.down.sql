-- Removes the hash chain and the event-id deduplication. The chain columns and the event ids
-- of rows stored since 20261109140000 are dropped with them (a DROP COLUMN, not an UPDATE, so
-- the append-only trigger does not object); the rows themselves stay. Export the chain first
-- (`audit-chain export`) if it must survive the revert.

DROP TRIGGER audit_events_chain ON audit_events;
DROP TRIGGER audit_events_no_truncate ON audit_events;
DROP FUNCTION audit_events_chain();
DROP TABLE audit_chain_head;
DROP FUNCTION audit_chain_head_guard();
DROP FUNCTION audit_chain_row_hash(bytea, audit_events);
DROP FUNCTION audit_chain_micros(timestamptz);
DROP FUNCTION audit_chain_field(bytea);

ALTER TABLE audit_events
    DROP CONSTRAINT audit_events_chained,
    DROP CONSTRAINT audit_events_event_id_present,
    DROP CONSTRAINT audit_events_chain_seq_key,
    DROP CONSTRAINT audit_events_event_id_key;

ALTER TABLE audit_events
    DROP COLUMN row_hash,
    DROP COLUMN prev_hash,
    DROP COLUMN recorded_at,
    DROP COLUMN chain_format,
    DROP COLUMN chain_seq,
    DROP COLUMN event_id;
