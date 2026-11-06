-- Bank channel: the bank enrols its own customers from a photo.
--
-- `bank_customers` links the bank's customer reference to the pseudonymous user id that
-- face templates hang on. The reference lives here and nowhere else: Qdrant payloads keep
-- only the user id. `consents` records what the customer agreed to (policy version and the
-- moment the bank reports); it holds no biometric data and is kept when the link is removed.

CREATE TABLE bank_customers (
    tenant_id uuid NOT NULL REFERENCES tenants (id),
    customer_ref text NOT NULL
        CHECK (length(customer_ref) BETWEEN 1 AND 128 AND customer_ref ~ '^[A-Za-z0-9._:-]+$'),
    user_id uuid NOT NULL UNIQUE REFERENCES users (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, customer_ref)
);

CREATE TABLE consents (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id),
    -- Version of the consent text the customer accepted.
    version text NOT NULL CHECK (length(version) BETWEEN 1 AND 64),
    -- When the customer agreed, as reported by the bank.
    granted_at timestamptz NOT NULL,
    -- When this gateway stored the report.
    recorded_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX consents_user_idx ON consents (user_id, recorded_at DESC);
