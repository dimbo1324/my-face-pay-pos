-- Terminal administration (stage S11) is audited as its own event kind: every register,
-- block, unblock and revoke of a terminal, with the operator that asked for it in `reason`.

ALTER TYPE audit_kind ADD VALUE IF NOT EXISTS 'terminal_admin';
