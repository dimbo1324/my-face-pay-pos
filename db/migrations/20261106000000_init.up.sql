-- FacePay schema, version 1.
--
-- Personal data lives here and only here; face vectors live in Qdrant and are linked by
-- the pseudonymous ids below. Nothing in this schema can hold an image or an embedding.

CREATE TYPE terminal_status AS ENUM ('active', 'suspended', 'revoked');
CREATE TYPE user_status AS ENUM ('active', 'blocked', 'erased');
CREATE TYPE template_status AS ENUM ('active', 'revoked');
CREATE TYPE decision AS ENUM (
    'matched',
    'not_found',
    'ambiguous',
    'liveness_failed',
    'quality_rejected',
    'model_incompatible'
);
CREATE TYPE audit_kind AS ENUM (
    'identification',
    'enrollment',
    'revocation',
    'erasure',
    'access_denied'
);
CREATE TYPE liveness_verdict AS ENUM ('live', 'spoof', 'uncertain');

-- A merchant or bank that owns a separate set of customers.
CREATE TABLE tenants (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    -- Whether a matched customer's name may be shown on the terminal.
    show_display_name boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE terminals (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL REFERENCES tenants (id),
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    -- SHA-256 of the DER client certificate, lower-case hex; the mTLS identity.
    certificate_fingerprint char(64) NOT NULL UNIQUE
        CHECK (certificate_fingerprint ~ '^[0-9a-f]{64}$'),
    status terminal_status NOT NULL DEFAULT 'active',
    can_enroll boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz
);

CREATE INDEX terminals_tenant_idx ON terminals (tenant_id);

CREATE TABLE users (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL REFERENCES tenants (id),
    display_name text CHECK (display_name IS NULL OR length(display_name) <= 80),
    status user_status NOT NULL DEFAULT 'active',
    created_at timestamptz NOT NULL DEFAULT now(),
    erased_at timestamptz,
    -- Erasure removes the name; the row stays so audit history keeps a valid reference.
    CHECK (status <> 'erased' OR (display_name IS NULL AND erased_at IS NOT NULL))
);

CREATE INDEX users_tenant_idx ON users (tenant_id);

-- Metadata of one face vector. The vector itself is the Qdrant point with the same id.
CREATE TABLE templates (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id),
    tenant_id uuid NOT NULL REFERENCES tenants (id),
    model_id text NOT NULL,
    model_version text NOT NULL,
    dimension integer NOT NULL CHECK (dimension BETWEEN 32 AND 4096),
    -- Qdrant collection holding the vector; one collection per model version.
    qdrant_collection text NOT NULL,
    quality_score real CHECK (quality_score BETWEEN 0 AND 1),
    status template_status NOT NULL DEFAULT 'active',
    created_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz,
    CHECK ((status = 'revoked') = (revoked_at IS NOT NULL))
);

CREATE INDEX templates_user_idx ON templates (user_id);
CREATE INDEX templates_active_idx ON templates (tenant_id, model_id, model_version)
    WHERE status = 'active';

-- Append-only record of decisions. No image, crop or embedding, by construction.
CREATE TABLE audit_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    occurred_at timestamptz NOT NULL,
    request_id uuid NOT NULL,
    kind audit_kind NOT NULL,
    tenant_id uuid REFERENCES tenants (id),
    terminal_id uuid REFERENCES terminals (id),
    user_id uuid REFERENCES users (id),
    template_id uuid REFERENCES templates (id),
    decision decision,
    -- Machine-readable reason, for example TERMINAL_UNAUTHORIZED or REQUEST_REPLAYED.
    reason text,
    model_id text,
    model_version text,
    score real,
    liveness liveness_verdict,
    latency_ms integer CHECK (latency_ms >= 0)
);

CREATE INDEX audit_events_time_idx ON audit_events (occurred_at DESC);
CREATE INDEX audit_events_request_idx ON audit_events (request_id);
CREATE INDEX audit_events_user_idx ON audit_events (user_id, occurred_at DESC)
    WHERE user_id IS NOT NULL;

CREATE FUNCTION audit_events_are_append_only() RETURNS trigger
    LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'audit_events is append-only';
END;
$$;

CREATE TRIGGER audit_events_no_update
    BEFORE UPDATE OR DELETE ON audit_events
    FOR EACH ROW EXECUTE FUNCTION audit_events_are_append_only();
