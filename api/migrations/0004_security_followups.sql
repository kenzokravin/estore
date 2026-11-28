-- Security follow-ups (SECURITY.md S3, S4, S5, S20; FINANCE disputes; invoice + ACP crash safety).

-- S5: TOTP replay protection. Last accepted 30 s time-step per admin; a code is only accepted for a
-- step strictly greater than this (atomic UPDATE … WHERE totp_last_step < $step).
ALTER TABLE admins ADD COLUMN totp_last_step BIGINT NOT NULL DEFAULT 0;

-- Invoice checkout: the order row is written first (pending_invoice), then Stripe is called with an
-- idempotency key derived from the order id; a Stripe failure marks the order failed.
ALTER TABLE orders DROP CONSTRAINT orders_status_check;
ALTER TABLE orders ADD CONSTRAINT orders_status_check CHECK (status IN
    ('pending','pending_invoice','failed','paid','invoiced','shipped','delivered','cancelled','refunded','partially_refunded'));
CREATE INDEX orders_pending_invoice_idx ON orders(created_at) WHERE status IN ('pending_invoice','failed');

-- S3: buyer IP (checkout / ACP request) for same-network affiliate fraud checks. Truncated to /24 · /48
-- after 30 days by the nightly job (S20).
ALTER TABLE orders ADD COLUMN ip INET;
ALTER TABLE affiliates ADD COLUMN apply_ip INET;

-- Disputes: ledger is AUD-only. amount_aud comes from the Stripe balance transaction (settlement
-- currency) or, failing that, the order's own AUD/charge ratio.
ALTER TABLE disputes ADD COLUMN amount_aud BIGINT;

-- ACP: PaymentIntent remembered on the session the moment Stripe returns it, so a completion retried
-- after a crash re-uses the existing charge instead of creating a second one.
ALTER TABLE acp_sessions ADD COLUMN payment_intent TEXT;
CREATE INDEX acp_sessions_in_progress_idx ON acp_sessions(updated_at) WHERE status = 'in_progress';

-- S4/S17: SES bounce/complaint suppression (from the SNS events endpoint).
ALTER TABLE customers ADD COLUMN email_suppressed_at TIMESTAMPTZ;
ALTER TABLE customers ADD COLUMN email_suppressed_reason TEXT;
