-- Fails while a payment in another currency (RUB, XXX) exists: such rows must be settled or
-- removed by an operator first; the payment guard refuses to delete them on purpose.

ALTER TABLE payments DROP CONSTRAINT payments_currency_check;

ALTER TABLE payments ADD CONSTRAINT payments_currency_check CHECK (currency IN ('UYU', 'USD'));
