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

## Data section (`/admin/data`) — queued 2026-11-28

| # | Topic | Decision |
|---|---|---|
| 28 | Data | Superadmin only (PLAN 19a replaces owner/finance). Metrics: orders, revenue (gross, net ex-GST), gross profit, contribution, net profit, AOV, units, new vs returning customers, refunds. Period presets: Today, 7D, 30D, 90D, MTD, QTD, FY (AU Jul–Jun), YTD, 12M, All Time, Custom. Granularity auto (hour/day/week/month) + manual override. Compare to previous period / same period last year (dashed line). Split by channel / collection / product / customer type (retail, operator, agentic). Chart: line/area/bar toggle, multi-metric overlay (max 2 y-axes), hover crosshair tooltip, legend toggles, keyboard accessible, data-table fallback, CSV + PNG export. Totals strip with Δ vs compare. Controls reflected in URL. Timezone Australia/Sydney |
| 29 | Data API | `GET /api/admin/data/timeseries?metrics=orders,revenue_net&from&to&grain=day&compare=prev|yoy&split=channel` → `{ grain, series:[{metric, split?, points:[{t, v}]}], compare?, totals }`. SQL via `date_trunc` in `AT TIME ZONE 'Australia/Sydney'` + `generate_series` gap fill; profit metrics from ledger. Rollup table `finance_daily` if range > 90d (rule 4). Max 2 years per request at day grain. *Built:* rollup deferred until queries exceed ~200 ms; ledger metrics can't be split (422 `split_unsupported`); `from` omitted = All Time; 1–4 metrics (UI: 2, two y-axes only when units differ) |

## Affiliate socials — queued

| # | Topic | Decision |
|---|---|---|
| 30 | Socials | Affiliates have `socials` jsonb: instagram, tiktok, youtube, facebook, x, website (+ follower counts optional). Captured on `/affiliates` apply form (at least one required), editable in admin and by affiliate in their dashboard. URLs validated (https, platform host allowlist, handle normalised e.g. `@reefjack` → `https://instagram.com/reefjack`), rendered `rel="noopener noreferrer nofollow" target="_blank"`. Admin affiliate profile shows icon links + list column icons |

## Dashboard To-Do (`/admin` dashboard panel) — queued

| # | Topic | Decision |
|---|---|---|
| 31 | To-Do | Auto-generated action list on the dashboard. Each item: urgency (Critical / High / Normal / Low), title, detail, date of issue, link to the fix. Sorted urgency → oldest issue first. Role-filtered (finance-only items superadmin only). Badge count in sidebar Dashboard item. *Built:* dismissals are team-wide; Clear All / Restore All act only on the fingerprints the user saw; aggregate items (dead stock, commissions payable) use the month as entity so they resurface monthly |
| 32 | Sources | **Critical**: dispute evidence due ≤ 3 days; order flagged (amount/discount mismatch, Radar high risk); webhook processing failures; invoice stuck (`pending_invoice` > 1h); live sale with LOSS items. **High**: refund/return requests awaiting approval; paid orders unshipped > 2 business days; out-of-stock variants on active products; ACP session released after crash; operator BECS direct debit failed / mandate inactive. **Normal**: low stock (≤ threshold); operator + affiliate applications pending; contact messages unanswered > 24h (incl. international order enquiries); PO past expected date; sale ending in 24h; affiliate fraud flags; operator card expired or expiring within 30 days. **Low**: dead stock > 90d; payouts not reconciled; draft posts scheduled-without-publish; affiliate commissions payable |
| 33 | Clearing | Items **auto-resolve** when the underlying condition clears (refund processed, stock received, etc.). Manual actions: **Done** (dismiss), **Snooze** (1 day / 1 week). A dismissed item reappears only if its condition **worsens** (fingerprint = source + entity + severity; e.g. low → out of stock) or a new instance appears. Dismiss/snooze audited. "Show cleared" toggle. Table `todo_dismissals (fingerprint, admin_id, action, until, at)`; items computed live by one UNION query per role (cached 30s), no stored item rows |
| 34 | API | `GET /api/admin/todo` → `{ items:[{fingerprint, urgency, source, title, detail, issued_at, href, entity_type, entity_id}], counts:{critical,high,normal,low} }`; `POST /api/admin/todo/:fingerprint/dismiss`, `/snooze {days}`, `DELETE .../dismiss` (restore) |

## Newsletter stats — locked 2026-11-28

| # | Topic | Decision |
|---|---|---|
| 60 | Newsletter tracking + stats | Per-recipient HMAC tokens; click redirect only to the campaign's frozen link list (no open redirect) + newsletter UTMs; 1×1 open pixel with Apple MPP / proxy flag; scanner UAs + clicks < 2 s after send ignored; unsubscribes / bounces / complaints attributed to the send. Subscribers page (both roles): Subscribers, Net Growth, Click-Through (headline engagement), Click-To-Open, Open Rate (approx.), Unsubscribe Rate, Bounce · Complaint, Newsletter Revenue + welcome-code use, growth bars, sign-ups by source. Newsletter page per campaign: recipients, delivered, opens (approx.), unique clicks, CTR, unsubscribes, revenue (orders within 7 days of a click) |
