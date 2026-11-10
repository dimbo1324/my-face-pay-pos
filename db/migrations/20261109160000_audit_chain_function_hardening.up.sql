-- Hardens the audit chain functions (stage S11 review): EXECUTE is no longer granted to
-- PUBLIC, and each function runs with a search_path that holds only pg_catalog (and the
-- session's temporary schema last), every table and function reference being schema-qualified
-- instead. The logic and the hash output are byte-for-byte those of 20261109140000.
-- The trigger is SECURITY DEFINER, so inserts under the INSERT-only audit role are unchanged.

CREATE OR REPLACE FUNCTION public.audit_chain_field(value bytea) RETURNS bytea
    LANGUAGE sql IMMUTABLE
    SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE
        WHEN value IS NULL THEN '\x00'::bytea
        ELSE '\x01'::bytea || int4send(octet_length(value)) || value
    END
$$;

CREATE OR REPLACE FUNCTION public.audit_chain_micros(moment timestamptz) RETURNS bytea
    LANGUAGE sql IMMUTABLE
    SET search_path = pg_catalog, pg_temp AS $$
    SELECT int8send((extract(epoch FROM moment) * 1000000)::bigint)
$$;

CREATE OR REPLACE FUNCTION public.audit_chain_row_hash(prev bytea, r public.audit_events) RETURNS bytea
    LANGUAGE sql STABLE
    SET search_path = pg_catalog, pg_temp AS $$
    SELECT sha256(
        public.audit_chain_field(convert_to('facepay.audit.row.v1', 'UTF8'))
        || public.audit_chain_field(prev)
        || public.audit_chain_field(int8send(r.chain_seq))
        || public.audit_chain_field(int2send(r.chain_format))
        || public.audit_chain_field(convert_to(r.event_id, 'UTF8'))
        || public.audit_chain_field(uuid_send(r.id))
        || public.audit_chain_field(public.audit_chain_micros(r.occurred_at))
        || public.audit_chain_field(public.audit_chain_micros(r.recorded_at))
        || public.audit_chain_field(uuid_send(r.request_id))
        || public.audit_chain_field(convert_to(r.kind::text, 'UTF8'))
        || public.audit_chain_field(uuid_send(r.tenant_id))
        || public.audit_chain_field(uuid_send(r.terminal_id))
        || public.audit_chain_field(uuid_send(r.user_id))
        || public.audit_chain_field(uuid_send(r.template_id))
        || public.audit_chain_field(convert_to(r.decision::text, 'UTF8'))
        || public.audit_chain_field(convert_to(r.reason, 'UTF8'))
        || public.audit_chain_field(convert_to(r.model_id, 'UTF8'))
        || public.audit_chain_field(convert_to(r.model_version, 'UTF8'))
        || public.audit_chain_field(float4send(r.score))
        || public.audit_chain_field(convert_to(r.liveness::text, 'UTF8'))
        || public.audit_chain_field(int4send(r.latency_ms))
    )
$$;

CREATE OR REPLACE FUNCTION public.audit_events_chain() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER
    SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    head public.audit_chain_head%ROWTYPE;
BEGIN
    SELECT * INTO STRICT head FROM public.audit_chain_head WHERE singleton FOR UPDATE;

    IF NEW.event_id IS NOT NULL
        AND EXISTS (SELECT 1 FROM public.audit_events WHERE event_id = NEW.event_id) THEN
        RETURN NULL;
    END IF;

    NEW.chain_seq := head.seq + 1;
    NEW.chain_format := 1;
    NEW.recorded_at := clock_timestamp();
    NEW.prev_hash := head.row_hash;
    NEW.row_hash := public.audit_chain_row_hash(head.row_hash, NEW);

    UPDATE public.audit_chain_head
    SET seq = NEW.chain_seq, row_hash = NEW.row_hash, advanced_at = NEW.recorded_at
    WHERE singleton;

    RETURN NEW;
END;
$$;

REVOKE ALL ON FUNCTION
    public.audit_chain_field(bytea),
    public.audit_chain_micros(timestamptz),
    public.audit_chain_row_hash(bytea, public.audit_events),
    public.audit_events_chain()
    FROM PUBLIC;
