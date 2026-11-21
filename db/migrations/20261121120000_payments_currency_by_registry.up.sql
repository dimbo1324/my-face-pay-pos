-- The list of currencies moves to the application's registry (`facepay_store::Currency`,
-- decision D-42): adding or deleting a currency is one line of code and never a migration. The
-- database keeps only the shape of an ISO 4217 alphabetic code; the payment adapter stores
-- nothing it has not parsed through the registry.

ALTER TABLE payments DROP CONSTRAINT payments_currency_check;

ALTER TABLE payments ADD CONSTRAINT payments_currency_check CHECK (currency ~ '^[A-Z]{3}$');
