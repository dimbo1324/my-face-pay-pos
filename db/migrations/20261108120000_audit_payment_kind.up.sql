-- Payments are audited next to identifications: the gateway records every sale and void a
-- terminal asked for, with the payer the identification decision named and the result.
-- The amount is not part of the audit trail; the payment row keeps it.

ALTER TYPE audit_kind ADD VALUE IF NOT EXISTS 'payment';
