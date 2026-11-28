-- Saved payment methods + reordering (PLAN 51–55).
--
-- Stripe holds every credential (PCI SAQ A). We keep only the ids and the display facts a person needs
-- to pick a method: type, brand, last4, expiry, bank name (BECS). Never a PAN, BSB or account number.

-- A method belongs to exactly one owner: a retail customer OR an operator org (Stripe Customer per org).
CREATE TABLE payment_methods (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    customer_id      UUID REFERENCES customers(id) ON DELETE CASCADE,
    org_id           UUID REFERENCES orgs(id) ON DELETE CASCADE,
    stripe_pm        TEXT NOT NULL UNIQUE,
    stripe_customer  TEXT NOT NULL,
    type             TEXT NOT NULL CHECK (type IN ('card', 'au_becs_debit', 'link')),
    brand            TEXT,
    last4            TEXT CHECK (last4 IS NULL OR last4 ~ '^[0-9]{2,4}$'),
    exp_month        INT CHECK (exp_month IS NULL OR exp_month BETWEEN 1 AND 12),
    exp_year         INT,
    bank_name        TEXT,
    is_default       BOOLEAN NOT NULL DEFAULT false,
    -- BECS mandate health (To-Do): set when a mandate goes inactive or a debit fails.
    mandate_failed_at TIMESTAMPTZ,
    mandate_failure  TEXT,
    added_by         UUID REFERENCES customers(id) ON DELETE SET NULL,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((customer_id IS NULL) <> (org_id IS NULL))
);
CREATE INDEX payment_methods_customer_idx ON payment_methods(customer_id) WHERE customer_id IS NOT NULL;
CREATE INDEX payment_methods_org_idx ON payment_methods(org_id) WHERE org_id IS NOT NULL;
CREATE UNIQUE INDEX payment_methods_default_customer_idx ON payment_methods(customer_id) WHERE is_default AND customer_id IS NOT NULL;
CREATE UNIQUE INDEX payment_methods_default_org_idx ON payment_methods(org_id) WHERE is_default AND org_id IS NOT NULL;
CREATE INDEX payment_methods_mandate_failed_idx ON payment_methods(mandate_failed_at) WHERE mandate_failed_at IS NOT NULL;

-- Stripe Customer lookups from webhooks (payment_method.attached carries only the Stripe customer id).
CREATE UNIQUE INDEX customers_stripe_customer_idx ON customers(stripe_customer) WHERE stripe_customer IS NOT NULL;
CREATE UNIQUE INDEX orgs_stripe_customer_idx ON orgs(stripe_customer) WHERE stripe_customer IS NOT NULL;

-- Operator saved order lists: named templates of variant × qty ("Crew Uniform Pack").
CREATE TABLE order_lists (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id      UUID NOT NULL REFERENCES orgs(id) ON DELETE CASCADE,
    name        TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    created_by  UUID REFERENCES customers(id) ON DELETE SET NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX order_lists_org_name_idx ON order_lists(org_id, lower(name));

CREATE TABLE order_list_items (
    list_id     UUID NOT NULL REFERENCES order_lists(id) ON DELETE CASCADE,
    variant_id  UUID NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    qty         INT NOT NULL CHECK (qty BETWEEN 1 AND 10000),
    PRIMARY KEY (list_id, variant_id)
);

-- One-click reorder confirms. The client sends one idempotency key per Confirm click; a retry (double
-- click, network timeout) returns the stored outcome instead of creating a second order or charge.
CREATE TABLE reorder_attempts (
    customer_id      UUID NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    idempotency_key  TEXT NOT NULL CHECK (length(idempotency_key) BETWEEN 8 AND 80),
    org_id           UUID NOT NULL REFERENCES orgs(id) ON DELETE CASCADE,
    order_id         UUID REFERENCES orders(id) ON DELETE SET NULL,
    status           TEXT NOT NULL DEFAULT 'started',
    response         JSONB,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (customer_id, idempotency_key)
);
CREATE INDEX reorder_attempts_order_idx ON reorder_attempts(order_id) WHERE order_id IS NOT NULL;

-- Reorders awaiting payment (3DS / BECS processing) are `pending`; the job expires abandoned ones.
CREATE INDEX orders_pending_pi_idx ON orders(created_at) WHERE status = 'pending' AND stripe_payment_intent IS NOT NULL;
