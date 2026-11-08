-- PostgreSQL cannot remove a value from an enum type, and existing audit rows may carry it,
-- so this migration is deliberately not reverted. The extra value is harmless to older code:
-- it never reads or writes it.
SELECT 1;
