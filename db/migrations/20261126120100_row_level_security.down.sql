DROP POLICY IF EXISTS audit_events_backup_read ON audit_events;
DROP POLICY IF EXISTS audit_events_verifier_read ON audit_events;
DROP POLICY IF EXISTS audit_events_writer_insert ON audit_events;
DROP POLICY IF EXISTS audit_events_tenant_read ON audit_events;
ALTER TABLE audit_events NO FORCE ROW LEVEL SECURITY;
ALTER TABLE audit_events DISABLE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS payments_backup_read ON payments;
DROP POLICY IF EXISTS payments_reconciler_access ON payments;
DROP POLICY IF EXISTS payments_tenant_isolation ON payments;
ALTER TABLE payments NO FORCE ROW LEVEL SECURITY;
ALTER TABLE payments DISABLE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS terminals_backup_read ON terminals;
DROP POLICY IF EXISTS terminals_mtls_lookup ON terminals;
DROP POLICY IF EXISTS terminals_tenant_isolation ON terminals;
ALTER TABLE terminals NO FORCE ROW LEVEL SECURITY;
ALTER TABLE terminals DISABLE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS consents_backup_read ON consents;
DROP POLICY IF EXISTS consents_tenant_isolation ON consents;
ALTER TABLE consents NO FORCE ROW LEVEL SECURITY;
ALTER TABLE consents DISABLE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS bank_customers_backup_read ON bank_customers;
DROP POLICY IF EXISTS bank_customers_tenant_isolation ON bank_customers;
ALTER TABLE bank_customers NO FORCE ROW LEVEL SECURITY;
ALTER TABLE bank_customers DISABLE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS templates_backup_read ON templates;
DROP POLICY IF EXISTS templates_tenant_isolation ON templates;
ALTER TABLE templates NO FORCE ROW LEVEL SECURITY;
ALTER TABLE templates DISABLE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS users_backup_read ON users;
DROP POLICY IF EXISTS users_tenant_isolation ON users;
ALTER TABLE users NO FORCE ROW LEVEL SECURITY;
ALTER TABLE users DISABLE ROW LEVEL SECURITY;

DROP FUNCTION IF EXISTS facepay_system_scope();
DROP FUNCTION IF EXISTS facepay_current_tenant();
