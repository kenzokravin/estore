-- Phase 2: finance, inventory, sales, accountability (docs/FINANCE.md). Money = BIGINT minor units.

-- ── roles + MFA ────────────────────────────────────────────────
ALTER TABLE admins DROP CONSTRAINT admins_role_check;
ALTER TABLE admins ADD CONSTRAINT admins_role_check CHECK (role IN ('owner','finance','editor','fulfilment'));
ALTER TABLE admins ADD COLUMN totp_pending TEXT;
-- false = signed in but must enrol TOTP before anything else (owner/finance).
ALTER TABLE admin_sessions ADD COLUMN mfa_ok BOOLEAN NOT NULL DEFAULT true;

-- ── existing tables ────────────────────────────────────────────
ALTER TABLE orgs ADD COLUMN type TEXT, ADD COLUMN website TEXT, ADD COLUMN moq INT NOT NULL DEFAULT 1;
ALTER TABLE variants ADD COLUMN low_stock_threshold INT NOT NULL DEFAULT 5;
ALTER TABLE order_items ADD COLUMN unit_cost_aud BIGINT;          -- COGS snapshot at sale
ALTER TABLE orders
    ADD COLUMN radar_risk_score INT,
    ADD COLUMN radar_risk_level TEXT,
    ADD COLUMN shipping_cost_aud BIGINT,                           -- actual carrier cost
    ADD COLUMN stripe_charge TEXT;
CREATE INDEX orders_charge_idx ON orders(stripe_charge);

ALTER TABLE webhook_events
    ADD COLUMN id UUID NOT NULL DEFAULT gen_random_uuid() UNIQUE,
    ADD COLUMN provider TEXT NOT NULL DEFAULT 'stripe',
    ADD COLUMN payload JSONB,
    ADD COLUMN processed_at TIMESTAMPTZ,
    ADD COLUMN error TEXT;
CREATE INDEX webhook_events_received_idx ON webhook_events(received_at DESC);
CREATE INDEX webhook_events_error_idx ON webhook_events(received_at DESC) WHERE error IS NOT NULL;

-- ── accountability ─────────────────────────────────────────────
CREATE TABLE order_events (
    id       UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    type     TEXT NOT NULL,
    data     JSONB,
    actor    TEXT
);
CREATE INDEX order_events_order_idx ON order_events(order_id, at);

CREATE TABLE price_history (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    variant_id UUID NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    currency   TEXT NOT NULL,
    old_amount BIGINT,
    new_amount BIGINT,
    at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    actor      TEXT
);
CREATE INDEX price_history_variant_idx ON price_history(variant_id, at DESC);

CREATE TABLE login_events (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    subject_type TEXT NOT NULL CHECK (subject_type IN ('admin','customer')),
    subject_id   UUID,
    email        TEXT,
    ip           INET,
    ua           TEXT,
    success      BOOLEAN NOT NULL,
    at           TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX login_events_at_idx ON login_events(at DESC);
CREATE INDEX login_events_subject_idx ON login_events(subject_id, at DESC);

-- ── inventory ──────────────────────────────────────────────────
CREATE TABLE stock_movements (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    variant_id    UUID NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    location_id   TEXT NOT NULL DEFAULT 'main',
    qty           INT NOT NULL,
    reason        TEXT NOT NULL CHECK (reason IN ('sale','return','po_receive','adjust','damage','count','cancel','initial')),
    ref_type      TEXT,
    ref_id        TEXT,
    unit_cost_aud BIGINT,
    note          TEXT,
    at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    actor         TEXT
);
CREATE INDEX stock_movements_variant_idx ON stock_movements(variant_id, at DESC);
CREATE INDEX stock_movements_at_idx ON stock_movements(at DESC, id DESC);

CREATE TABLE variant_costs (
    variant_id      UUID PRIMARY KEY REFERENCES variants(id) ON DELETE CASCADE,
    avg_cost_aud    BIGINT NOT NULL DEFAULT 0,
    manual_cost_aud BIGINT,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE suppliers (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name       TEXT NOT NULL,
    contact    TEXT,
    email      TEXT,
    currency   TEXT NOT NULL DEFAULT 'AUD',
    lead_days  INT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE SEQUENCE po_number_seq START 1;
CREATE TABLE purchase_orders (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    number      TEXT NOT NULL UNIQUE DEFAULT ('PO-' || lpad(nextval('po_number_seq')::text, 4, '0')),
    supplier_id UUID NOT NULL REFERENCES suppliers(id),
    status      TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','ordered','partial','received','cancelled')),
    currency    TEXT NOT NULL DEFAULT 'AUD',
    fx_to_aud   DOUBLE PRECISION NOT NULL DEFAULT 1,
    freight     BIGINT NOT NULL DEFAULT 0,
    duty        BIGINT NOT NULL DEFAULT 0,
    other_costs BIGINT NOT NULL DEFAULT 0,
    notes       TEXT NOT NULL DEFAULT '',
    ordered_at  TIMESTAMPTZ,
    expected_at DATE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX purchase_orders_supplier_idx ON purchase_orders(supplier_id);

CREATE TABLE purchase_order_items (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    po_id        UUID NOT NULL REFERENCES purchase_orders(id) ON DELETE CASCADE,
    variant_id   UUID NOT NULL REFERENCES variants(id),
    qty_ordered  INT NOT NULL CHECK (qty_ordered > 0),
    qty_received INT NOT NULL DEFAULT 0 CHECK (qty_received >= 0),
    unit_cost    BIGINT NOT NULL CHECK (unit_cost >= 0)          -- PO currency minor units
);
CREATE INDEX purchase_order_items_po_idx ON purchase_order_items(po_id);

-- ── money ──────────────────────────────────────────────────────
CREATE TABLE expense_categories (
    name TEXT PRIMARY KEY,
    sort INT NOT NULL DEFAULT 0
);
INSERT INTO expense_categories (name, sort) VALUES
    ('Advertising',1),('Shipping',2),('Packaging',3),('Software',4),('Fees',5),('Wages',6),('Rent',7),
    ('Samples',8),('Professional Services',9),('Other',10);

CREATE TABLE expenses (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    date          DATE NOT NULL,
    supplier      TEXT NOT NULL DEFAULT '',
    category      TEXT NOT NULL REFERENCES expense_categories(name),
    description   TEXT NOT NULL DEFAULT '',
    amount_aud    BIGINT NOT NULL CHECK (amount_aud >= 0),  -- inc GST
    gst_aud       BIGINT NOT NULL DEFAULT 0 CHECK (gst_aud >= 0),
    gst_claimable BOOLEAN NOT NULL DEFAULT true,
    channel       TEXT,                                       -- attribution channel key for CAC
    receipt_url   TEXT,
    recurring     TEXT CHECK (recurring IN ('monthly')),
    created_by    TEXT,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX expenses_date_idx ON expenses(date DESC);
CREATE INDEX expenses_channel_idx ON expenses(channel, date) WHERE channel IS NOT NULL;

CREATE TABLE payouts (
    id           TEXT PRIMARY KEY,              -- Stripe po_…
    amount       BIGINT NOT NULL,
    currency     TEXT NOT NULL DEFAULT 'aud',
    arrival_date DATE,
    status       TEXT NOT NULL,
    created      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE stripe_balance_txns (
    id           TEXT PRIMARY KEY,              -- txn_…
    type         TEXT NOT NULL,
    amount       BIGINT NOT NULL,               -- settlement currency (AUD) minor
    fee          BIGINT NOT NULL DEFAULT 0,
    net          BIGINT NOT NULL,
    currency     TEXT NOT NULL DEFAULT 'aud',
    created      TIMESTAMPTZ NOT NULL,
    available_on TIMESTAMPTZ,
    payout_id    TEXT,
    source_id    TEXT,                          -- ch_/re_/dp_…
    order_id     UUID REFERENCES orders(id) ON DELETE SET NULL
);
CREATE INDEX stripe_balance_txns_order_idx ON stripe_balance_txns(order_id);
CREATE INDEX stripe_balance_txns_payout_idx ON stripe_balance_txns(payout_id);
CREATE INDEX stripe_balance_txns_created_idx ON stripe_balance_txns(created);
CREATE INDEX stripe_balance_txns_source_idx ON stripe_balance_txns(source_id);

CREATE TABLE disputes (
    id              TEXT PRIMARY KEY,           -- dp_…
    charge_id       TEXT,
    order_id        UUID REFERENCES orders(id) ON DELETE SET NULL,
    amount          BIGINT NOT NULL,
    currency        TEXT NOT NULL,
    reason          TEXT,
    status          TEXT NOT NULL,
    evidence_due_by TIMESTAMPTZ,
    created         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX disputes_status_idx ON disputes(status, evidence_due_by);

CREATE TABLE refund_requests (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id      UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    return_id     UUID REFERENCES returns(id) ON DELETE SET NULL,
    amount        BIGINT NOT NULL CHECK (amount > 0),   -- order currency minor
    amount_aud    BIGINT NOT NULL,
    reason        TEXT,
    restock       BOOLEAN NOT NULL DEFAULT false,
    status        TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','approved','rejected','processed')),
    repeat_flag   BOOLEAN NOT NULL DEFAULT false,
    requested_by  TEXT,
    approved_by   TEXT,
    note          TEXT,
    stripe_refund TEXT,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    decided_at    TIMESTAMPTZ
);
CREATE INDEX refund_requests_status_idx ON refund_requests(status, created_at DESC);
CREATE INDEX refund_requests_order_idx ON refund_requests(order_id);

-- Double-entry ledger (AUD). Every source posts balanced lines (Σ debit = Σ credit).
CREATE TABLE ledger_entries (
    id          BIGSERIAL PRIMARY KEY,
    at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    account     TEXT NOT NULL,
    debit       BIGINT NOT NULL DEFAULT 0 CHECK (debit >= 0),
    credit      BIGINT NOT NULL DEFAULT 0 CHECK (credit >= 0),
    currency    TEXT NOT NULL DEFAULT 'AUD',
    source_type TEXT NOT NULL,
    source_id   TEXT NOT NULL,
    memo        TEXT
);
CREATE INDEX ledger_entries_account_idx ON ledger_entries(account, at);
CREATE INDEX ledger_entries_source_idx ON ledger_entries(source_type, source_id);
CREATE INDEX ledger_entries_at_idx ON ledger_entries(at);

CREATE FUNCTION ledger_immutable() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'ledger_entries is append-only; post a reversing entry';
END;
$$ LANGUAGE plpgsql;
CREATE TRIGGER ledger_no_update BEFORE UPDATE OR DELETE ON ledger_entries
    FOR EACH ROW EXECUTE FUNCTION ledger_immutable();

-- ── sales / promotions ─────────────────────────────────────────
CREATE TABLE sales (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name        TEXT NOT NULL,
    status      TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','scheduled','live','ended')),
    type        TEXT NOT NULL CHECK (type IN ('percent','fixed','set_price')),
    value       BIGINT NOT NULL,                 -- percent 1–90 or AUD cents
    starts_at   TIMESTAMPTZ,
    ends_at     TIMESTAMPTZ,
    block_codes BOOLEAN NOT NULL DEFAULT true,
    banner_text TEXT,
    template    BOOLEAN NOT NULL DEFAULT false,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX sales_status_idx ON sales(status, starts_at);

CREATE TABLE sale_targets (
    sale_id     UUID NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
    target_type TEXT NOT NULL CHECK (target_type IN ('all','collection','product','variant')),
    target_id   UUID,
    position    INT NOT NULL DEFAULT 0
);
CREATE INDEX sale_targets_sale_idx ON sale_targets(sale_id);

CREATE TABLE sale_excludes (
    sale_id    UUID NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
    variant_id UUID NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    PRIMARY KEY (sale_id, variant_id)
);

-- Frozen at go-live: which variants are in the sale and at what price/cost (reporting + pricing lookup).
CREATE TABLE sale_variant_snapshot (
    sale_id      UUID NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
    variant_id   UUID NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    price_before BIGINT NOT NULL,
    sale_price   BIGINT NOT NULL,
    cost_at_live BIGINT NOT NULL DEFAULT 0,
    flag         TEXT NOT NULL DEFAULT 'ok' CHECK (flag IN ('ok','thin','loss')),
    PRIMARY KEY (sale_id, variant_id)
);
CREATE INDEX sale_variant_snapshot_variant_idx ON sale_variant_snapshot(variant_id);

ALTER TABLE order_items ADD COLUMN sale_id UUID REFERENCES sales(id) ON DELETE SET NULL;
CREATE INDEX order_items_sale_idx ON order_items(sale_id);

-- Commission payable is a liability until paid out.
ALTER TABLE affiliate_payouts ADD COLUMN period TEXT;

-- Campaign audiences can target an RFM segment (`rfm:Champions` …).
ALTER TABLE campaigns DROP CONSTRAINT campaigns_segment_check;
ALTER TABLE campaigns ADD CONSTRAINT campaigns_segment_check
    CHECK (segment IN ('all','customers','operators','affiliates') OR segment LIKE 'rfm:%');
