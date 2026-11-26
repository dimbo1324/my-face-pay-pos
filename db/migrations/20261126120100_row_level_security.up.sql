-- Row-Level Security (RLS) with FORCE ROW LEVEL SECURITY on every tenant-scoped table.
--
-- Fail-closed tenant isolation:
--   * Normal service queries MUST run inside a transaction with
--       SELECT set_config('app.tenant_id', '<uuid>', true);
--     When `app.tenant_id` is unset or empty, `facepay_current_tenant()` returns NULL and
--     `tenant_id = NULL` evaluates to unknown (false), returning 0 rows and refusing writes.
--   * Narrow, explicit system scopes (`SELECT set_config('app.system_scope', '<scope>', true)`)
--     cover the four legitimate cross-tenant or pre-tenant operations:
--       - `terminal_lookup`: gateway mTLS lookup by certificate fingerprint before tenant_id is known
--       - `reconciler`: payment-adapter background reconciler and stuck-payment monitor
--       - `audit_writer`: audit-service INSERTs (tenant_id may be NULL for unreferenced/denied events)
--       - `audit_verifier`: audit-chain verify / export / anchor reads
--   * The read-only backup role (`facepay_backup`) keeps SELECT visibility across all tables so
--     logical dumps (`pg_dump`) remain complete without granting BYPASSRLS.

CREATE FUNCTION facepay_current_tenant() RETURNS uuid
    LANGUAGE sql STABLE
    SET search_path = pg_catalog AS $$
    SELECT NULLIF(current_setting('app.tenant_id', true), '')::uuid
$$;

CREATE FUNCTION facepay_system_scope() RETURNS text
    LANGUAGE sql STABLE
    SET search_path = pg_catalog AS $$
    SELECT COALESCE(current_setting('app.system_scope', true), '')
$$;

-- users
ALTER TABLE users ENABLE ROW LEVEL SECURITY;
ALTER TABLE users FORCE ROW LEVEL SECURITY;

CREATE POLICY users_tenant_isolation ON users
    FOR ALL
    USING (tenant_id = facepay_current_tenant())
    WITH CHECK (tenant_id = facepay_current_tenant());

CREATE POLICY users_backup_read ON users
    FOR SELECT
    USING (current_user = 'facepay_backup');

-- templates
ALTER TABLE templates ENABLE ROW LEVEL SECURITY;
ALTER TABLE templates FORCE ROW LEVEL SECURITY;

CREATE POLICY templates_tenant_isolation ON templates
    FOR ALL
    USING (tenant_id = facepay_current_tenant())
    WITH CHECK (tenant_id = facepay_current_tenant());

CREATE POLICY templates_backup_read ON templates
    FOR SELECT
    USING (current_user = 'facepay_backup');

-- bank_customers
ALTER TABLE bank_customers ENABLE ROW LEVEL SECURITY;
ALTER TABLE bank_customers FORCE ROW LEVEL SECURITY;

CREATE POLICY bank_customers_tenant_isolation ON bank_customers
    FOR ALL
    USING (tenant_id = facepay_current_tenant())
    WITH CHECK (tenant_id = facepay_current_tenant());

CREATE POLICY bank_customers_backup_read ON bank_customers
    FOR SELECT
    USING (current_user = 'facepay_backup');

-- consents (tenant_id derived via users.user_id)
ALTER TABLE consents ENABLE ROW LEVEL SECURITY;
ALTER TABLE consents FORCE ROW LEVEL SECURITY;

CREATE POLICY consents_tenant_isolation ON consents
    FOR ALL
    USING (
        EXISTS (
            SELECT 1 FROM users u
            WHERE u.id = consents.user_id AND u.tenant_id = facepay_current_tenant()
        )
    )
    WITH CHECK (
        EXISTS (
            SELECT 1 FROM users u
            WHERE u.id = consents.user_id AND u.tenant_id = facepay_current_tenant()
        )
    );

CREATE POLICY consents_backup_read ON consents
    FOR SELECT
    USING (current_user = 'facepay_backup');

-- terminals
ALTER TABLE terminals ENABLE ROW LEVEL SECURITY;
ALTER TABLE terminals FORCE ROW LEVEL SECURITY;

CREATE POLICY terminals_tenant_isolation ON terminals
    FOR ALL
    USING (tenant_id = facepay_current_tenant())
    WITH CHECK (tenant_id = facepay_current_tenant());

CREATE POLICY terminals_mtls_lookup ON terminals
    FOR SELECT
    USING (facepay_system_scope() = 'terminal_lookup');

CREATE POLICY terminals_backup_read ON terminals
    FOR SELECT
    USING (current_user = 'facepay_backup');

-- payments
ALTER TABLE payments ENABLE ROW LEVEL SECURITY;
ALTER TABLE payments FORCE ROW LEVEL SECURITY;

CREATE POLICY payments_tenant_isolation ON payments
    FOR ALL
    USING (tenant_id = facepay_current_tenant())
    WITH CHECK (tenant_id = facepay_current_tenant());

CREATE POLICY payments_reconciler_access ON payments
    FOR ALL
    USING (facepay_system_scope() = 'reconciler')
    WITH CHECK (facepay_system_scope() = 'reconciler');

CREATE POLICY payments_backup_read ON payments
    FOR SELECT
    USING (current_user = 'facepay_backup');

-- audit_events
ALTER TABLE audit_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE audit_events FORCE ROW LEVEL SECURITY;

CREATE POLICY audit_events_tenant_read ON audit_events
    FOR SELECT
    USING (tenant_id = facepay_current_tenant());

CREATE POLICY audit_events_writer_insert ON audit_events
    FOR INSERT
    WITH CHECK (facepay_system_scope() = 'audit_writer');

CREATE POLICY audit_events_verifier_read ON audit_events
    FOR SELECT
    USING (facepay_system_scope() = 'audit_verifier');

CREATE POLICY audit_events_backup_read ON audit_events
    FOR SELECT
    USING (current_user = 'facepay_backup');
