-- Security review fixes.

-- Guest checkouts are linked to the customer row with that email (LTV/RFM), but must not show up
-- in that account until the email is proven (pre-registration hijack: someone registers your
-- email with a password, then sees the orders you place as a guest).
ALTER TABLE orders ADD COLUMN guest BOOLEAN NOT NULL DEFAULT false;

-- Explicit restock lines for a refund: [{variant_id, qty}]. NULL + restock = everything not yet restocked
-- (only allowed for full refunds). Partial refunds no longer restock the whole order.
ALTER TABLE refund_requests ADD COLUMN restock_items JSONB;
