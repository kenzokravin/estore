# Financials, Inventory & Accountability — Spec

Builds on `docs/PLAN.md` (decisions 1–18). Ships as migration `0002_finance.sql` + admin `/admin/finance/*`, `/admin/inventory/*`, `/admin/customers/*`.

## Locked (2026-11-28)

| # | Topic | Decision |
|---|---|---|
| 19 | COGS | **Weighted-average landed cost** from purchase orders. PO freight/duty/other allocated across received units by value. Manual cost override per variant when no PO |
| 20 | Ledger | Double-entry `ledger_entries` (account, debit, credit, currency=AUD, source_type, source_id). Single source for P&L |
| 21 | Roles | Add `finance` role: financials, expenses, POs, reconciliation. Owner sees all |
| 22 | Scope now | See "Build now" below. Later: reviews, fulfilment analytics, supplier perf, forecasting, affinity, error-log table. Skip: fraud engine (use Stripe Radar score), subscriptions, multi-warehouse (keep `location_id`), churn ML, scoring (RFM covers) |

## Tables (0002)

- `order_events` (order_id, at, type, data jsonb, actor)
- `price_history` (variant_id, currency, old_amount, new_amount, at, actor)
- `stock_movements` (variant_id, location_id, qty ±, reason ['sale','return','po_receive','adjust','damage','count'], ref_type, ref_id, unit_cost, at, actor). Stock = Σ qty (cached on `variants.stock`, updated in same tx)
- `low_stock_threshold` column on variants
- `login_events` (subject_type admin|customer, subject_id, email, ip, ua, success, at)
- `refund_requests` (order_id, amount, reason, status pending|approved|rejected|processed, requested_by, approved_by); settings `refund_auto_approve_max` (minor units), `refund_repeat_threshold`
- `webhook_events` (provider, event_id UNIQUE, type, payload, received_at, processed_at, error)
- `suppliers` (name, contact, email, currency, lead_days)
- `purchase_orders` (supplier_id, number, status draft|ordered|partial|received|cancelled, currency, fx_to_aud, freight, duty, other_costs, ordered_at, expected_at)
- `purchase_order_items` (po_id, variant_id, qty_ordered, qty_received, unit_cost)
- `variant_costs` (variant_id, avg_cost_aud, manual_cost_aud null, updated_at) — avg recomputed on receive: `(old_qty*old_avg + recv_qty*landed_unit) / (old_qty+recv_qty)`; landed_unit = unit_cost*fx + allocated extras
- `order_items.unit_cost_aud` snapshotted at sale (COGS)
- `expenses` (date, supplier, category, description, amount_aud, gst_aud, gst_claimable bool, channel null, receipt_url, recurring_rule null, created_by)
- `expense_categories` (seed: Advertising, Shipping, Packaging, Software, Fees, Wages, Rent, Samples, Professional Services, Other)
- `stripe_balance_txns` (id, type, amount, fee, net, currency, available_on, payout_id, source_id, order_id)
- `payouts` (stripe id, amount, arrival_date, status)
- `disputes` (stripe id, order_id, amount, reason, status, evidence_due_by)
- `ledger_entries` (see #20). Accounts: `sales`, `gst_payable`, `gst_receivable`, `discounts`, `refunds`, `cogs`, `inventory`, `stripe_fees`, `shipping_cost`, `commission`, `expense:<category>`, `stripe_balance`, `bank`
- Order: `radar_risk_score`, `radar_risk_level`, `shipping_cost_aud` (actual)

## Reports (`/admin/finance`)

- **P&L** (month/quarter/custom, vs prior): Revenue ex-GST − refunds − discounts = Net revenue; − COGS = **Gross profit**; − Stripe fees − shipping cost − commission = **Contribution margin**; − expenses by category = **Net profit**.
- **Unit economics**: AOV, units/order, COGS/order, gross margin %, contribution/order, **CAC by channel** (expenses tagged channel ÷ new customers first-touch that channel), **LTV** (avg contribution per customer over life), repeat rate, payback months.
- **SKU profitability**: units, net revenue, COGS, allocated fees + discounts, gross & contribution margin, sorted.
- **GST / BAS**: per quarter — G1 total sales, 1A GST on sales, 1B GST on purchases, net payable. CSV.
- **Reconciliation**: orders ⇄ Stripe charges (missing/mismatch), refunds ⇄ original charge, payouts → included balance txns.
- **Disputes**: open, due dates, alerts.
- **Exports**: P&L, ledger, expenses (Xero-friendly columns).

## Inventory (`/admin/inventory`)

Stock levels, movements log, manual adjust (reason required → audit), low-stock (daily email + badge), dead stock (0 sales 90d, cash tied up = stock × avg cost), suppliers, POs (create → order → receive partial/full).

## Customers (`/admin/customers`)

Profile: orders, LTV, channel, RFM segment, newsletter, logins, refunds. RFM: quintile scores R/F/M → segments Champions, Loyal, Potential, New, At Risk, Can't Lose, Lost. Segments usable as newsletter audiences.

## Sales / Promotions (`/admin/sales`) — locked 2026-11-28

| # | Topic | Decision |
|---|---|---|
| 23 | Sales | Automatic price reductions (no code). Scope: all / collections / products / variants / smart picks (low performers = worst 90d sell-through, dead stock, overstock > X days cover, bottom N contribution). Discount: % / fixed / set price, nice-rounded per currency |
| 24 | Loss check | Per variant: sale price ex-GST − landed cost − est. Stripe fee (1.75% + 30c, setting) − est. shipping/order (setting). < 0 → LOSS (red), < target margin (setting, default 15%) → THIN (orange). Also checks worst case with max applicable code. Summary + filter + "exclude all loss items" |
| 25 | Go live | Draft → **Confirm screen** (scope count, variants affected, loss/thin list, est. margin impact, codes blocked?, dates, banner preview; loss items require typing `CONFIRM LOSS`) → Live. Or schedule start/end (AEST/AEDT aware). End Now. All transitions audited |
| 26 | Overlap | Lowest price wins, never stack. Per-sale "block all codes" (default on for templates); else per-code exclude-sale flag. Operators pay min(contract, sale) |
| 27 | Storefront | While any sale is live: nav gains a **"SALE" tab in accent `#FF4F1F`** (first item, links `/sale`, hidden when none live; header reads `/api/sales/active` → `{ live: bool, banner_text }`). Strike-through compare-at, orange SALE tag, optional site banner, auto `/sale` page, agent catalog reflects sale price immediately. Templates (e.g. "Black Friday 20% Everything"). Per-sale report: revenue, units, margin, uplift vs prior 4 weeks |

Tables: `sales` (name, status draft|scheduled|live|ended, type, value, starts_at, ends_at, block_codes, banner_text, template bool), `sale_targets` (sale_id, target_type all|collection|product|variant, target_id), `sale_variant_snapshot` (sale_id, variant_id, price_before, sale_price, cost_at_live, flag) frozen at go-live for reporting. Effective price resolved in `money.rs`: min(base/override, active sale, operator contract).
