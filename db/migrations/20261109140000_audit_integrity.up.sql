-- Audit integrity (stage S11): deduplication by event id and a hash chain over audit rows.
--
-- Deduplication. `event_id` is the producer's stable id of an event (AuditEvent.event_id).
-- It is UNIQUE, so a redelivery, or an outbox retry after the stream's one-hour duplicate
-- window, never stores a second row. Rows written before this migration keep NULL: they
-- cannot be updated (the table is append-only), and NULLs never collide in a UNIQUE index.
-- Every new row must carry an id; the CHECK is NOT VALID, so it binds new rows only.
--
-- Hash chain. Every new row gets a position `chain_seq`, the encoding format
-- `chain_format`, the time it was stored `recorded_at`, the `row_hash` of the row before it
-- (`prev_hash`) and its own `row_hash`: SHA-256 of a versioned, length-prefixed encoding of
-- the previous hash and every stored field (`audit_chain_row_hash`; the verifier implements
-- the same encoding independently in `crates/facepay-store/src/audit_chain.rs`). The trigger
-- computes all of it, whoever inserts: a client cannot choose these columns.
--
-- Order. The single row of `audit_chain_head` is locked FOR UPDATE by every insert and held
-- until its transaction ends, so inserts from any number of audit-service instances are
-- serialised and commit in chain order. The head only advances, one position per row.
--
-- Rows from before this migration are anchored, not rewritten: `genesis_hash` folds them,
-- ordered by id, into one hash that the first chained row points back to.
--
-- Immutability. `audit_events_no_update` still refuses UPDATE and DELETE of any row, which
-- covers the new columns; TRUNCATE of either table is now refused as well. An owner who
-- disables the triggers can still rewrite everything: only the exported chain segments in
-- write-once storage make that detectable (docs/architecture/threat-model.md 7.7).

ALTER TABLE audit_events
    ADD COLUMN event_id text,
    ADD COLUMN chain_seq bigint,
    ADD COLUMN chain_format smallint,
    ADD COLUMN recorded_at timestamptz,
    ADD COLUMN prev_hash bytea,
    ADD COLUMN row_hash bytea;

ALTER TABLE audit_events
    ADD CONSTRAINT audit_events_event_id_key UNIQUE (event_id),
    ADD CONSTRAINT audit_events_chain_seq_key UNIQUE (chain_seq);

ALTER TABLE audit_events
    ADD CONSTRAINT audit_events_event_id_present CHECK (
        event_id IS NOT NULL AND length(event_id) BETWEEN 1 AND 200
    ) NOT VALID,
    ADD CONSTRAINT audit_events_chained CHECK (
        chain_seq IS NOT NULL
        AND chain_format IS NOT NULL
        AND recorded_at IS NOT NULL
        AND octet_length(prev_hash) = 32
        AND octet_length(row_hash) = 32
    ) NOT VALID;

CREATE TABLE audit_chain_head (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    genesis_hash bytea NOT NULL CHECK (octet_length(genesis_hash) = 32),
    legacy_rows bigint NOT NULL CHECK (legacy_rows >= 0),
    seq bigint NOT NULL CHECK (seq >= 0),
    row_hash bytea NOT NULL CHECK (octet_length(row_hash) = 32),
    advanced_at timestamptz NOT NULL
);

-- One field of the encoding: 0x00 for NULL, otherwise 0x01, the length as four bytes
-- big-endian, and the bytes.
CREATE FUNCTION audit_chain_field(value bytea) RETURNS bytea
    LANGUAGE sql IMMUTABLE
    SET search_path = pg_catalog AS $$
    SELECT CASE
        WHEN value IS NULL THEN '\x00'::bytea
        ELSE '\x01'::bytea || int4send(octet_length(value)) || value
    END
$$;

-- Microseconds since the Unix epoch as eight bytes big-endian.
CREATE FUNCTION audit_chain_micros(moment timestamptz) RETURNS bytea
    LANGUAGE sql IMMUTABLE
    SET search_path = pg_catalog AS $$
    SELECT int8send((extract(epoch FROM moment) * 1000000)::bigint)
$$;

-- Encoding format 1. Changing a field, its order or its rendering, or adding a column to
-- `audit_events`, needs a new format number, a new tag and the same change in
-- `audit_chain.rs`; until then a new column is not protected by the chain.
CREATE FUNCTION audit_chain_row_hash(prev bytea, r audit_events) RETURNS bytea
    LANGUAGE sql STABLE
    SET search_path = pg_catalog, public AS $$
    SELECT sha256(
        audit_chain_field(convert_to('facepay.audit.row.v1', 'UTF8'))
        || audit_chain_field(prev)
        || audit_chain_field(int8send(r.chain_seq))
        || audit_chain_field(int2send(r.chain_format))
        || audit_chain_field(convert_to(r.event_id, 'UTF8'))
        || audit_chain_field(uuid_send(r.id))
        || audit_chain_field(audit_chain_micros(r.occurred_at))
        || audit_chain_field(audit_chain_micros(r.recorded_at))
        || audit_chain_field(uuid_send(r.request_id))
        || audit_chain_field(convert_to(r.kind::text, 'UTF8'))
        || audit_chain_field(uuid_send(r.tenant_id))
        || audit_chain_field(uuid_send(r.terminal_id))
        || audit_chain_field(uuid_send(r.user_id))
        || audit_chain_field(uuid_send(r.template_id))
        || audit_chain_field(convert_to(r.decision::text, 'UTF8'))
        || audit_chain_field(convert_to(r.reason, 'UTF8'))
        || audit_chain_field(convert_to(r.model_id, 'UTF8'))
        || audit_chain_field(convert_to(r.model_version, 'UTF8'))
        || audit_chain_field(float4send(r.score))
        || audit_chain_field(convert_to(r.liveness::text, 'UTF8'))
        || audit_chain_field(int4send(r.latency_ms))
    )
$$;

DO $$
DECLARE
    hash bytea := decode(repeat('00', 32), 'hex');
    legacy bigint := 0;
    r audit_events;
BEGIN
    FOR r IN SELECT * FROM audit_events ORDER BY id LOOP
        hash := audit_chain_row_hash(hash, r);
        legacy := legacy + 1;
    END LOOP;

    INSERT INTO audit_chain_head (singleton, genesis_hash, legacy_rows, seq, row_hash, advanced_at)
    VALUES (true, hash, legacy, 0, hash, clock_timestamp());
END;
$$;

-- Runs as the owner, so the INSERT-only audit role needs no right on the head. A repeated
-- event id is skipped here, after the head lock is held, so the check cannot race and the
-- head never advances for a row that is not stored. `ON CONFLICT DO NOTHING` in
-- the insert stays as the second line.
CREATE FUNCTION audit_events_chain() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER
    SET search_path = pg_catalog, public AS $$
DECLARE
    head audit_chain_head%ROWTYPE;
BEGIN
    SELECT * INTO STRICT head FROM audit_chain_head WHERE singleton FOR UPDATE;

    IF NEW.event_id IS NOT NULL
        AND EXISTS (SELECT 1 FROM audit_events WHERE event_id = NEW.event_id) THEN
        RETURN NULL;
    END IF;

    NEW.chain_seq := head.seq + 1;
    NEW.chain_format := 1;
    NEW.recorded_at := clock_timestamp();
    NEW.prev_hash := head.row_hash;
    NEW.row_hash := audit_chain_row_hash(head.row_hash, NEW);

    UPDATE audit_chain_head
    SET seq = NEW.chain_seq, row_hash = NEW.row_hash, advanced_at = NEW.recorded_at
    WHERE singleton;

    RETURN NEW;
END;
$$;

CREATE TRIGGER audit_events_chain
    BEFORE INSERT ON audit_events
    FOR EACH ROW EXECUTE FUNCTION audit_events_chain();

CREATE TRIGGER audit_events_no_truncate
    BEFORE TRUNCATE ON audit_events
    FOR EACH STATEMENT EXECUTE FUNCTION audit_events_are_append_only();

CREATE FUNCTION audit_chain_head_guard() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public AS $$
BEGIN
    IF TG_OP <> 'UPDATE' THEN
        RAISE EXCEPTION 'the audit chain head is never inserted, deleted or truncated';
    END IF;

    IF NEW.singleton IS DISTINCT FROM OLD.singleton
        OR NEW.genesis_hash IS DISTINCT FROM OLD.genesis_hash
        OR NEW.legacy_rows IS DISTINCT FROM OLD.legacy_rows
        OR NEW.seq IS DISTINCT FROM OLD.seq + 1 THEN
        RAISE EXCEPTION 'the audit chain head only advances, one row at a time';
    END IF;

    RETURN NEW;
END;
$$;

CREATE TRIGGER audit_chain_head_guard
    BEFORE INSERT OR UPDATE OR DELETE ON audit_chain_head
    FOR EACH ROW EXECUTE FUNCTION audit_chain_head_guard();

CREATE TRIGGER audit_chain_head_no_truncate
    BEFORE TRUNCATE ON audit_chain_head
    FOR EACH STATEMENT EXECUTE FUNCTION audit_chain_head_guard();
