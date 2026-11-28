# API Contract (web ⇄ api)

JSON, snake_case. Money = integer minor units (`amount` + `currency`). All public endpoints accept `?currency=XXX` (default AUD).
Errors: `{ "error": { "code": "string", "message": "string" } }` with proper HTTP status.
Sessions: cookie `ss_sid` (customer), `ss_admin` (admin). httpOnly, Secure, SameSite=Lax. Web SSR forwards cookies to api.
Base URL: web server-side uses `API_URL` (e.g. `http://api:8080`); browser uses same-origin `/api` (Caddy routes it).

## Types

```ts
type Money = { amount: number; currency: string; formatted: string }; // formatted e.g. "$89.95", "¥8,800"

type ProductSummary = {
  id: string; slug: string; title: string; subtitle: string | null;
  price: Money; compare_at: Money | null;           // lowest variant price
  image: Image | null; hover_image: Image | null;
  featured: boolean; badges: string[];              // e.g. ["new","sale"]
};

type Image = { url: string; alt: string; width: number; height: number; srcset: string | null };

type Product = ProductSummary & {
  description_html: string;
  specs: { key: string; value: string }[];
  options: { name: string; values: string[] }[];    // e.g. Size [S,M,L], Colour [Navy]
  variants: Variant[];
  images: Image[];
  collections: { slug: string; title: string }[];
  size_chart: SizeChart | null;                     // product override, else shared chart (name set only for shared)
  seo: { title: string; description: string; og_image: string | null };
};

// length_columns = columns the storefront converts on the cm/in toggle (default: numeric columns after the first).
type SizeChart = { name: string | null; unit: 'cm' | 'in'; columns: string[]; rows: string[][]; length_columns?: number[] };

type ProductList = {
  items: ProductSummary[]; total: number; page: number; per_page: number;
  facets: {
    collections: { slug: string; title: string; count: number }[];   // every collection, count may be 0
    sizes: { value: string; count: number }[];                       // `Size` option, else `Volume`; S→XXL, then numeric, then A–Z
    colours: { value: string; count: number }[];                     // `Colour` option
    price_min: Money | null; price_max: Money | null;                // effective price range (request currency)
    in_stock: number; on_sale: number;
  };
};

type Variant = {
  id: string; sku: string; options: Record<string, string>;
  price: Money; compare_at: Money | null; in_stock: boolean; stock: number;
};

type Collection = { slug: string; title: string; description: string | null; hero: Image | null; products: ProductSummary[] };

type PostSummary = { slug: string; title: string; excerpt: string; cover: Image | null; published_at: string; tags: string[]; author: string };
type Post = PostSummary & { body_html: string; seo: { title: string; description: string; og_image: string | null } };
type Page = { slug: string; title: string; body_html: string; seo: { title: string; description: string } };

type Cart = { id: string; items: CartItem[]; subtotal: Money; discount: Money | null; code: string | null; shipping_note: string; total: Money };
type CartItem = { id: string; variant_id: string; product_slug: string; title: string; options: Record<string,string>; image: Image | null; qty: number; unit: Money; line: Money };
```

## Public endpoints

| Method | Path | Body / Query | Returns |
|---|---|---|---|
| GET | `/api/health` | | `{ ok: true }` |
| GET | `/api/products` | `?collection=&size=&colour=&price_min=&price_max=&in_stock=&on_sale=&featured=&q=&sort=&page=&per_page=` | `ProductList` (see below) |
| GET | `/api/products/:slug` | | `Product` |
| GET | `/api/products/:slug/recommendations` | | `ProductSummary[]` (≤ 4): admin-pinned `related_product_ids` (in order) → co-purchased (order_items co-occurrence on paid/shipped orders) → same collection → featured fill. Excludes the product and anything with no stock. One ranking query; cached 60 s like other public GETs |
| GET | `/api/collections` | | `{ items: {slug,title,hero}[] }` |
| GET | `/api/collections/:slug` | | `Collection` |
| GET | `/api/posts` | `?page=&tag=` | `{ items: PostSummary[], total }` |
| GET | `/api/posts/:slug` | | `Post` |
| GET | `/api/pages/:slug` | | `Page` |
| GET | `/api/settings/public` | | `{ socials: {instagram,youtube,facebook,tiktok}, abn, free_shipping_threshold: Money, currencies: string[] }` |
| GET | `/api/cart` | | `Cart` (creates if none, sets `ss_cart` cookie) |
| POST | `/api/cart/items` | `{ variant_id, qty }` | `Cart` |
| PATCH | `/api/cart/items/:id` | `{ qty }` | `Cart` |
| DELETE | `/api/cart/items/:id` | | `Cart` |
| POST | `/api/cart/code` | `{ code }` | `Cart` or 422 `code_invalid` / `code_not_combinable` |
| DELETE | `/api/cart/code` | | `Cart` |
| POST | `/api/checkout` | `{ currency }` | `{ client_secret }` (Stripe Embedded Checkout) |
| GET | `/api/checkout/status` | `?session_id=` | `{ status, order_number }` |
| POST | `/api/subscribe` | `{ email, source }` | `{ ok }` (sends double opt-in) |
| GET | `/api/subscribe/confirm` | `?token=` | redirect `/community/confirmed` |
| GET | `/api/unsubscribe` | `?token=` | redirect; `POST` = one-click |
| POST | `/api/contact` | `{ name, email, topic, message }` | `{ ok }` |
| POST | `/api/visit` | `{ landing, referrer, utm_source, utm_medium, utm_campaign, utm_content, utm_term, ref }` | `{ ok }` (sets `ss_vid` + `ss_ref` cookies) |
| POST | `/api/stripe/webhook` | Stripe event | 200 |

### Product list filters (`GET /api/products`)

- `collection`, `size`, `colour`: comma-separated values, OR within a param, AND across params (≤ 20 values each).
- Variant-level filters (`size`, `colour`, `in_stock`, `on_sale`, price) must all hold for **the same variant** ("M in Navy, in stock, under $100").
- `price_min` / `price_max`: request-currency **minor units**, compared against the variant's effective AUD price (live sales applied) converted at the current FX rate — approximate for non-AUD (nice rounding / per-currency overrides are display-only).
- `on_sale=true`: a live sale price **or** `compare_at > price` (matches the `sale` badge). `in_stock=true`: stock > 0.
- `sort`: `featured` (default) · `newest` · `price_asc` · `price_desc` · `relevance` (default when `q` is set). Anything else → 422 `invalid_sort` (whitelist → static SQL fragment, S8). Price sorts use the cheapest matching variant.
- Facets are disjunctive: each facet's counts apply every filter except its own, so the shopper can widen a selection. Computed in SQL from one CTE (page + facets = 2 queries run concurrently, then the usual summary batch). `per_page` 1–100 (default 24), `page` ≤ 1000.

## Auth endpoints

| `/api/account/register` `login` `logout` `magic-link` `me` `orders` `addresses` |
| `/api/admin/login` `logout` `me` |

## Admin endpoints (`/api/admin/*`, require `ss_admin`)

CRUD (`GET list`, `GET :id`, `POST`, `PUT :id`, `DELETE :id`): `products` (incl. nested options/variants/prices/images/specs), `collections`, `posts`, `pages`, `discounts`, `affiliates`, `orgs`, `subscribers`, `campaigns` (+ `POST :id/test`, `POST :id/send`), `orders` (+ `POST :id/ship {carrier, tracking}`), `returns` (+ approve/refund), `settings`.
`POST /api/admin/uploads` multipart → `Image`.
`GET /api/admin/analytics?from=&to=` → `{ by_channel: [{channel, source, visits, orders, revenue}], affiliates: [...], totals }`.

### Implemented (phase 1, api)

- **Hidden admin**: every `/api/admin/*` response has `X-Robots-Tag: noindex, nofollow` + `Cache-Control: no-store`. No/expired session → **404** (not 401). Login: 5/min/IP + 10/15 min/email, uniform `invalid_credentials`; `totp_required` (422) only after a correct password on a TOTP account. Session: rolling `admin_session_days` (default 30), optional idle timeout (S21).
- **Audit (superadmin)**: `GET /api/admin/audit?actor=&entity_type=&entity_id=&action=&from=&to=&page=&per_page=&cursor=` → `{ items: AuditEntry[], total, next_cursor }` (keyset: pass `next_cursor` back as `cursor`). `GET /api/admin/audit.csv` (same filters). `actor` = uuid, email substring, or actor_type. `action` = prefix match.
- **Orders**: list rows `{id, number, placed_at, email, status, total: Money, channel (label), channel_key, flag, …}` + `next_cursor`; detail adds `items[].line: Money`, `shipping_address` (flat), `code`, `history`, `visits`. `POST /orders/:id/refund {amount?, restock?, reason?, restock_items?: [{order_item_id, qty}]}` (empty body = full refund; see Phase 2 notes). `POST /orders/:id/cancel` (invoiced/pending only). `GET /orders.csv?status=`.
- **Size charts** (both roles): `GET /size-charts` → `{ items: [{ id, name, data: SizeChart, products, created_at, updated_at }] }`, `GET /size-charts/:id`, `POST /size-charts { name, data }`, `PUT /size-charts/:id`, `DELETE /size-charts/:id` (products using it fall back to no chart). `data` = `{ unit: 'cm'|'in', columns (1–12), rows (1–40, one cell per column), length_columns? }`; 422 `invalid_size_chart` / `duplicate_name` (case-insensitive). Audited `size_chart.create|update|delete`.
- **Products** also accept/return `size_chart_id: uuid | null`, `size_chart: SizeChartData | null` (per-product override, wins over the shared chart) and `related_product_ids: uuid[]` (pinned "You May Also Like", ordered, ≤ 12; self and unknown ids dropped).
- **Products**: GET detail = editor shape (`variants[].price_aud/compare_at_aud/prices{CUR:amount}`, `collections: slug[]`, `seo{}`); PUT/POST accept it. `variants[].stock` is only applied to **new** variants (opening count, `initial` movement); for existing variants it is a read-only echo and ignored — change stock with `POST /inventory/adjust` (delta + reason + note). Unknown fields → 422 (read-only echoes like `id`, `updated_at` allowed). List rows include `price: Money` (AUD from-price).
- **Discounts**: `min_spend_aud`, `product_ids`, `collection_ids`, `uses`. **Posts**: `publish_at`, `status: scheduled` (= published + future date), `seo{}`. **Pages**: GET/PUT by slug or id; PUT to an unknown slug creates it. **Campaigns**: `send_at`; blocks `button{text,url}` (or `label/href`); `POST :id/send {send_at?}` schedules when future; `POST :id/test {email}`; list `opens/clicks` are ratios. **Collections**: PUT without `product_ids` keeps membership.
- **Settings**: GET/PUT accept the UI shape (`shipping.{standard,express,free_threshold,operator}_aud`, `welcome_discount_percent`, `affiliate_default_discount/commission`) plus raw keys.
- **Analytics**: `from`/`to` accept `YYYY-MM-DD` (inclusive) or RFC 3339; `channel` is the display label (`AI Assistant`), `channel_key` the slug. `GET /analytics.csv`.
- **Uploads**: JPEG/PNG/WebP only (magic bytes), ≤ 10 MB, re-encoded (metadata stripped) to 640/1280/1920/≤2400 px; returns `Image` with `srcset`. SVG rejected.
- **Other admin**: `subscribers` (+ `DELETE :id` = unsubscribe, `.csv`), `messages` (+ `POST :id/handled`), `admins` (superadmin; see Admin users below), `orgs/:id/prices` PUT `[{variant_id, price, moq}]`, `affiliates/payouts.csv`, `affiliates/:id/payout {reference}`, `returns/:id/{approve,reject,refund}`, `campaigns/:id/preview` (HTML).
- **Customer/partner extras**: `/api/account/{orders (items = count, lines = detail), returns}`, `/api/operators/apply` (anonymous form), `/api/operator/{me,org,catalog,orders,members}`, `/api/affiliates/apply`, `/api/affiliate/me` (Dash shape), `/api/cart/{bulk,reorder/:order_id,clear}`.
- **Rich text**: `[[product:slug]]` in any admin rich text renders to `<a class="product-card-inline" data-product="slug" href="/products/slug"><img …><span class="pc-title">…</span><span class="pc-price">…</span></a>` before sanitising.
- **Errors**: 429 `rate_limited`; 403 on cross-site non-GET (Origin / Sec-Fetch-Site); cart qty 1–99; JSON shape errors from axum extractors are plain-text 422.

## Agent endpoints (no `/api` prefix, served by api)

`GET /llms.txt`, `GET /agent`, `/agent/catalog.json`, `/agent/policies.json`, `POST /agent/acp/checkout_sessions`, `POST /agent/acp/checkout_sessions/:id`, `POST .../:id/complete`, `POST .../:id/cancel`, `POST /agent/mcp`.
All responses carry `X-Robots-Tag: noindex`.

## Phase 2 (finance/inventory/sales)

Conventions: all phase-2 admin money is **integer AUD cents** in fields suffixed `_aud` (no `Money` objects), except purchase-order line/cost fields, which are in the **PO currency's minor units**. Percentages are plain numbers (`27.5` = 27.5%). Dates `YYYY-MM-DD`, timestamps ISO-8601 UTC; the UI renders Australia/Sydney. All paths below are under `/api/admin` unless they start with `/api/`. Every mutation → `audit::record`. CSV endpoints stream `text/csv`.

Roles (`AdminMe.role`): `superadmin | admin` (PLAN 19a; migration 0006 mapped owner → superadmin, editor/fulfilment/finance → admin). Server enforces (`AdminUser::require_super` / `require_admin`):
- superadmin: everything.
- admin: products, collections, size charts, posts, pages, discounts, `/sales*`, campaigns, subscribers (+ stats), orders, `/returns*` (approve/refund only ≤ `refund_auto_approve_max_aud` and not repeat-flagged), `/inventory*`, `/purchase-orders*`, `/suppliers*`, `/customers*`, affiliates (+ flags, socials), orgs, messages, `/todo*`.
- superadmin only: `/finance/*`, `/expenses*`, `/data/*`, `/audit*`, `/settings` (GET + PUT), `/webhooks*`, `/logins`, `/admins*`, `/sessions*`, customer session lists / sign-out, affiliate payouts (`payouts.csv`, `payouts/mark-paid`), refund approval over the threshold. Otherwise 403 `forbidden`.
- 2FA is mandatory for both roles (S5): without TOTP the session is limited to `/me`, `/logout`, `/totp/*`.

### Storefront

| Method | Path | Returns |
|---|---|---|
| GET | `/api/sales/active` | `{ live: boolean, banner_text: string\|null, slug: string\|null, ends_at: string\|null }` (cacheable ≤ 60s) |
| GET | `/api/products?on_sale=true&sort=` | `ProductList` — products with ≥1 variant at an active sale price **or** marked down (`compare_at > price`); `compare_at` = pre-sale price; `badges` includes `"sale"` |

### Sales

```ts
type Target = { type: 'all' | 'collection' | 'product' | 'variant'; id: string | null; label: string };
type Sale = {
  id: string; name: string; status: 'draft' | 'scheduled' | 'live' | 'ended';
  type: 'percent' | 'fixed' | 'set_price'; value: number;          // percent 1–90, else AUD cents
  targets: Target[]; exclude_variant_ids: string[];
  block_codes: boolean; starts_at: string | null; ends_at: string | null;
  banner_text: string | null; template: boolean;
};
type SaleRow = { id; name; status; type; value; starts_at; ends_at; block_codes; banner_text; targets_summary: string; variants: number };
type LossRow = {
  variant_id: string; product_id: string; product_title: string; variant_label: string; sku: string;
  price_aud: number; sale_price_aud: number; landed_cost_aud: number; fee_aud: number; ship_aud: number;
  margin_aud: number; margin_pct: number; flag: 'ok' | 'thin' | 'loss'; worst_case_margin_aud: number; stock: number;
};
type LossCheck = { variants: LossRow[]; summary: { products: number; variants: number; loss: number; thin: number;
  est_margin_before_aud: number; est_margin_after_aud: number; margin_impact_aud: number; worst_case_code: string | null } };
type SmartPick = { variant_id: string; product_id: string; product_title: string; variant_label: string; sku: string;
  stock: number; units_90d: number; sell_through_pct: number; days_cover: number | null; contribution_aud: number; cash_tied_aud: number };
```

| Method | Path | Body / Query | Returns |
|---|---|---|---|
| GET | `/sales` | `?status=` | `{ items: SaleRow[], total }` |
| GET | `/sales/:id` | | `Sale` |
| POST | `/sales` | `Sale` without id | `{ id }` |
| PUT | `/sales/:id` | `Sale` | `{ id }` — 409 `not_editable` unless draft/scheduled |
| POST | `/sales/preview` | `{ type, value, targets, exclude_variant_ids? }` | `LossCheck`. Formula (FINANCE.md #24): `margin = round(sale_price/1.1) − landed − (sale_price × stripe_fee_pct + stripe_fee_fixed) − est_shipping`; `loss` if < 0, `thin` if `margin_pct < target_margin_pct`. Worst case also applies the largest still-usable code (none if `block_codes`). `variants` includes excluded ids so the UI can grey them |
| GET | `/sales/smart-picks` | `?kind=low_performers\|dead_stock\|overstock\|bottom_contribution&n=5&days=180` | `{ items: SmartPick[] }` |
| POST | `/sales/:id/go-live` | `{ confirm_loss: "CONFIRM LOSS" \| null }` | `Sale` — `scheduled` if `starts_at` is future, else `live`. 422 `loss_unconfirmed` if any non-excluded LOSS row and phrase missing. Writes `sale_variant_snapshot` |
| POST | `/sales/:id/end` | `{}` | `Sale` (`ended`, `ends_at` = now) |
| GET | `/sales/:id/report` | | `{ revenue_aud, units, orders, margin_aud, margin_pct, prior_4wk: { revenue_aud, units, margin_aud }, uplift_pct, by_day: [{ date, revenue_aud, units }], top: [{ product_title, units, revenue_aud, margin_aud }] }` |
| GET | `/variants` | `?q=` | `{ items: [{ variant_id, sku, label, product_title }] }` (max 50) |

### Finance

```ts
type Pnl = { revenue_ex_gst_aud; refunds_aud; discounts_aud; net_revenue_aud; cogs_aud; gross_profit_aud;
  stripe_fees_aud; shipping_cost_aud; commission_aud; contribution_aud;
  expenses: { category: string; amount_aud: number }[]; expenses_total_aud; net_profit_aud };   // numbers; cost lines as positive magnitudes
type Expense = { id: string; date: string; supplier: string; category: string; description: string;
  amount_aud: number /* inc GST */; gst_aud: number; gst_claimable: boolean; channel: string | null;
  receipt_url: string | null; recurring: 'monthly' | null };
```

| Method | Path | Query / Body | Returns |
|---|---|---|---|
| GET | `/finance/pnl` | `from, to, compare=prior` | `{ period: { from, to }, prior: { from, to }, current: Pnl, previous: Pnl, series: [{ month: 'YYYY-MM', net_revenue_aud, gross_profit_aud, net_profit_aud }] }` (series = trailing 12 months) |
| GET | `/finance/unit-economics` | `from, to` | `{ aov_aud, units_per_order, cogs_per_order_aud, gross_margin_pct, contribution_per_order_aud, ltv_aud, repeat_rate_pct, payback_months \| null, cac_by_channel: [{ channel, spend_aud, new_customers, cac_aud, ltv_cac \| null }] }` |
| GET | `/finance/sku` | `from, to` | `{ items: [{ variant_id, sku, product_title, variant_label, units, net_revenue_aud, cogs_aud, fees_aud, discounts_aud, gross_margin_aud, gross_margin_pct, contribution_aud, contribution_pct }] }` |
| GET | `/finance/gst` | `quarter=YYYY-Qn` (calendar quarter) | `{ quarter, from, to, g1_aud, a1_aud, b1_aud, net_payable_aud, lines: [{ date, type: 'sale' \| 'refund' \| 'expense', ref, amount_aud, gst_aud }] }` |
| GET | `/finance/gst.csv` | `quarter` | CSV of lines + G1/1A/1B/net rows |
| GET | `/finance/reconciliation` | `from, to` | `{ summary: { orders, charges, matched, missing_charge, missing_order, amount_mismatch, refunds_unlinked }, issues: [{ kind: 'missing_charge' \| 'missing_order' \| 'amount_mismatch' \| 'refund_unlinked', order_number \| null, charge_id \| null, order_aud \| null, charge_aud \| null, at }], payouts: [{ id, amount_aud, arrival_date, status, txn_count }] }` |
| GET | `/finance/payouts/:id` | | `{ id, amount_aud, arrival_date, status, txns: [{ id, type, amount_aud, fee_aud, net_aud, order_number \| null, created }] }` |
| GET | `/finance/disputes` | | `{ items: [{ id, order_number, amount_aud, reason, status, evidence_due_by, created }] }` (Stripe status/reason strings) |
| GET | `/finance/export/{pnl\|ledger\|expenses}.csv` | `from, to` | CSV (expenses use Xero bill-import columns) |
| GET | `/expenses` | `from, to, category` | `{ items: Expense[], total, sum_aud }` |
| POST / PUT / DELETE | `/expenses`, `/expenses/:id` | `Expense` | `{ id }` |
| GET | `/expense-categories` | | `{ items: string[] }` |
| GET | `/analytics.csv`, `/orders.csv`, `/subscribers.csv`, `/audit.csv` | same filters as JSON | CSV (already referenced by phase 1 UI) |

### Inventory

```ts
type PO = { id; number; supplier_id; supplier_name; status: 'draft' | 'ordered' | 'partial' | 'received' | 'cancelled';
  currency; fx_to_aud: number; freight: number; duty: number; other_costs: number;   // PO currency minor units
  ordered_at; expected_at; notes: string;
  items: [{ id; variant_id; sku; label; qty_ordered: number; qty_received: number; unit_cost: number }] };
```

Landed unit (AUD cents) = `(unit_cost + (freight + duty + other_costs) × (unit_cost × qty_ordered / Σ unit_cost × qty_ordered) / qty_ordered) × fx_to_aud` (× 100 for zero-decimal currencies). Weighted average on receive per FINANCE.md #19. The UI previews the same formula.

| Method | Path | Body / Query | Returns |
|---|---|---|---|
| GET | `/inventory` | `?q=&low=true` | `{ items: [{ variant_id, product_id, product_title, variant_label, sku, stock, threshold, avg_cost_aud, manual_cost_aud \| null, value_aud, units_30d, days_cover \| null, low }], totals: { units, value_aud, low_count } }` |
| PUT | `/inventory/:variant_id` | `{ threshold?, manual_cost_aud?: number \| null }` | row |
| POST | `/inventory/adjust` | `{ variant_id, qty /* ± */, reason: 'adjust' \| 'damage' \| 'count', note /* required */ }` | row; writes `stock_movements` |
| GET | `/inventory/movements` | `?variant_id=&reason=&page=` | `{ items: [{ id, at, sku, product_title, variant_label, qty, reason, ref_type \| null, ref_id \| null, unit_cost_aud \| null, actor, note \| null }], total }` |
| GET | `/inventory/dead-stock` | `?days=90` | `{ items: [{ variant_id, sku, product_title, variant_label, stock, last_sale_at \| null, avg_cost_aud, cash_tied_aud }], total_cash_aud }` |
| CRUD | `/suppliers`, `/suppliers/:id` | `{ id, name, contact, email, currency, lead_days }` | list → `{ items }` |
| GET | `/purchase-orders` | | `{ items: [{ id, number, supplier_name, status, currency, total /* goods, PO minor units */, ordered_at, expected_at }] }` |
| GET | `/purchase-orders/:id` | | `PO` |
| POST / PUT | `/purchase-orders`, `/purchase-orders/:id` | `PO` (draft only) | `{ id }` |
| POST | `/purchase-orders/:id/order` | `{}` | `PO` (`ordered`, `ordered_at` = now) |
| POST | `/purchase-orders/:id/receive` | `{ lines: [{ item_id, qty }] }` | `PO` (`partial` / `received`); 422 if qty > outstanding |
| POST | `/purchase-orders/:id/cancel` | `{}` | `PO` |

### Customers

| Method | Path | Query | Returns |
|---|---|---|---|
| GET | `/customers` | `q, segment, channel, newsletter=true\|false, page` | `{ items: [{ id, email, name \| null, orders, ltv_aud, last_order_at \| null, first_channel \| null, segment, newsletter }], total, segments: [{ segment, count }] }` |
| GET | `/customers/:id` | | `{ id, email, name, created_at, orders: [{ number, placed_at, status, total_aud }], ltv_aud, aov_aud, first_channel, last_channel, rfm: { r, f, m, segment }, newsletter: { status, since } \| null, logins: [{ at, ip, ua, success }], refunds: [{ order_number, amount_aud, status, at }], org: { id, name } \| null }` |
| GET | `/customers.csv` | `segment` | CSV |

Segments: `Champions`, `Loyal`, `Potential`, `New`, `At Risk`, `Can't Lose`, `Lost`. Campaign `segment` now accepts `all | customers | operators | affiliates | rfm:<Segment>`.

### Partners

| Method | Path | Body / Query | Returns |
|---|---|---|---|
| GET | `/affiliates` | `?status=` | `{ items: [{ id, name, email, code, status: 'pending' \| 'approved' \| 'rejected', platform, handle, discount_pct, commission_pct, clicks, orders, revenue_aud, pending_aud, payable_aud, paid_aud }] }` |
| PUT | `/affiliates/:id` | `{ status?, discount_pct?, commission_pct?, code? }` | `{ ok }` (approve creates the Stripe promotion code) |
| GET | `/affiliates/:id/commissions` | | `{ items: [{ order_number, at, amount_aud, status: 'pending' \| 'payable' \| 'paid' \| 'reversed' }] }` |
| GET | `/affiliates/payouts.csv` | `period=YYYY-MM` | CSV: name, email, code, amount (payable) |
| POST | `/affiliates/payouts/mark-paid` | `{ period }` | `{ ok, count, total_aud }` |
| GET | `/orgs` | `?status=` | `{ items: [{ id, name, abn, status, type, members, orders, revenue_aud, terms }] }` |
| GET | `/orgs/:id` | | `{ id, name, abn, status, type, contact_email, phone, website, terms: 'card' \| 'net14' \| 'net30', discount_pct, moq, members: [{ id, email, name, role: 'org_admin' \| 'buyer' }], prices: [{ variant_id, sku, label, base_aud, contract_aud \| null }] }` |
| PUT | `/orgs/:id` | partial of the above (`prices` replaces contract prices; `members[].role` updates roles) | `{ ok }` |
| POST | `/orgs/:id/members` | `{ email, role }` | member (sends invite) |
| DELETE | `/orgs/:id/members/:mid` | | `{ ok }` |
| GET | `/returns` | `?status=` | `{ items: [{ id, order_id, order_number, customer_email, amount_aud, reason, status: 'pending' \| 'approved' \| 'rejected' \| 'processed', requested_at, requested_by, needs_approval, repeat_flag }], auto_approve_max_aud }` |
| POST | `/returns/:id/approve` | `{}` | `{ ok }` — 403 `owner_required` if `needs_approval` and caller isn't owner; issues Stripe refund, reverses commission |
| POST | `/returns/:id/reject` | `{ note }` | `{ ok }` (emails the customer) |

### System

| Method | Path | Query | Returns |
|---|---|---|---|
| GET | `/webhooks` | `provider, type, errors=true, page` | `{ items: [{ id, provider, event_id, type, received_at, processed_at \| null, error \| null, payload }], total }` |
| POST | `/webhooks/:id/retry` | | `{ ok }` |
| GET | `/logins` | `subject_type, success, q, page` | `{ items: [{ id, at, subject_type, email, ip, ua, success }], total }` |

### Changes to existing admin shapes

- `GET /orders` rows add `radar_risk_level: 'normal' | 'elevated' | 'highest' | null`.
- `GET /orders/:id` adds `radar_risk_level`, `radar_risk_score: number | null`, `events: [{ at, type, data, actor }]` (from `order_events`).
- `GET/PUT /settings` add `refund_auto_approve_max_aud`, `refund_repeat_threshold`, `stripe_fee_pct`, `stripe_fee_fixed_aud`, `est_shipping_cost_aud`, `target_margin_pct`, `low_stock_email`.
- `GET /me` → `role` is `superadmin` or `admin`.
- Audit `entity_type` adds `sale`, `purchase_order`, `org`, `expense`, `supplier`.

### Bot protection on public forms (SECURITY.md S13)

`POST /api/subscribe`, `/api/contact`, `/api/affiliates/apply`, `/api/operators/apply` bodies now also carry:

- `hp: string` — honeypot (hidden `company_website` input). Must be `""`.
- `t: number` — ms between form render/hydration and submit.

Api: if `hp !== ""` or `t < 3000`, respond **200 `{ ok: true }`** (don't tell the bot) but store/send nothing; log at debug. Rate limits per S13 still apply.

### Web caching + headers (SECURITY.md S5–S7, DB #6)

- SSR HTML: `Cache-Control: public, s-maxage=60, stale-while-revalidate=300` + `Vary: Cookie, Accept-Language` only for GET/HEAD with no `ss_sid` / `ss_admin` / `ss_cart` cookie and no `Set-Cookie`; otherwise `private, no-store`. `/admin`, `/account`, `/checkout`, `/cart` always `private, no-store`.
- CSP from `kit.csp` (nonce, see `web/svelte.config.js`); `MEDIA_BASE_URL` origin appended to `img-src` at runtime. `Permissions-Policy` set in `hooks.server.ts`.
- Admin UI: any 401/404 from `/api/admin/*` re-checks `/api/admin/me`; if that also fails, redirects to `/admin?expired=1`. Api should return 404 (not 401) for expired admin sessions, per S5/#16.

### Phase 2 — implementation notes (api)

- **TOTP (S5)**: admins (both roles) without TOTP get a session limited to `/me`, `/logout`, `/totp/*`; everything else → 403 `totp_enrollment_required`. `GET /me` → `{ id, email, role, totp_enabled, totp_required }` (login response has the same two flags). `POST /totp/setup { current_code? }` → `{ secret, otpauth_url }` (render QR from `otpauth_url`); when TOTP is already enabled `current_code` is required (422 `current_code_required`, 422 `invalid_code` if wrong or already used) and the new secret stays pending — the old one keeps working until verify. `POST /totp/verify { code }` → `{ ok, totp_enabled: true }` (activates the pending secret, unlocks this session, revokes others; 409 `enrolment_changed` if setup was restarted meanwhile). Codes are single-use: a code whose 30 s step is ≤ the last accepted one is rejected (login → `invalid_credentials`). Next logins send `totp` with the password. `TOTP_ENFORCE=0` disables enforcement (dev only).
- **Refunds**: `POST /orders/:id/refund {amount?, restock?, reason?, restock_items?: [{order_item_id | variant_id, qty}]}` now creates a refund request. `restock: true` on a **partial** refund needs `restock_items` (422 `restock_items_required`); each line is capped at sold − already restocked (422 `invalid_restock`); a full refund with no lines restocks everything not yet restocked. `GET /orders/:id` items add `restocked_qty` and `restockable_qty`; the order adds `refundable: Money` (total − pending/approved/processed refunds). The request → `{ ok, status: 'processed' | 'pending', refund_id, needs_approval? }` (`pending` when it needs superadmin approval and the caller isn't one). Customer returns (`POST /api/account/returns`) create a pending refund request (amount = Σ unit × qty of listed items, else whole order; restock on). Refunds made in the Stripe dashboard are booked from `charge.refunded` as processed requests (`requested_by: "stripe"`, no restock).
- **Affiliate approve**: creates/updates our own discount code (mirrored to a one-off Stripe coupon at checkout), not a Stripe promotion code.
- **Ship**: `POST /orders/:id/ship` also accepts `shipping_cost_aud` (actual carrier cost → `shipping_cost` ledger line).
- **Sales**: membership is frozen at go-live (`sale_variant_snapshot`); products added to a collection later aren't in a live sale. Editing a scheduled sale drops it back to `draft` (re-run the loss check). `/sales/preview` also accepts `block_codes` (default true) for the worst case; `LossRow` adds `excluded: boolean`. Smart picks: `days` = no-sale window for `dead_stock`, days-of-cover threshold for `overstock`.
- **Campaign segments**: `rfm:<Segment>` accepted (DB check constraint updated in 0002).
- **Ledger accounts** beyond FINANCE.md: `commission_payable` (liability until affiliate payout), `accounts_receivable` (invoiced operator orders until `invoice.paid`). PO receive posts inventory ← bank (no accounts-payable yet). Stripe fees are booked gross (GST on fees not split out). Stock adjustments post inventory ↔ cogs at average cost.
- **Customers**: every order now links a customer row (guests get a passwordless one), so LTV/RFM include guests. Guest orders still only appear in the account UI after magic-link verification.
- **Invoice checkout** (`pay_by_invoice`): the order is committed first with status `pending_invoice` (stock reserved, no revenue), then Stripe is called with idempotency keys `inv-<order_id>-…` and `metadata[order_id]`; success → `invoiced` (+ receivable) and cart cleared; Stripe error → `failed` (stock released, commission reversed) and the error is returned. Order `status` may therefore be `pending_invoice` or `failed`. `GET /finance/reconciliation` adds issue kind `invoice_stuck` (pending > 15 min, or failed after a Stripe invoice id was recorded; `charge_id` = invoice id) and `summary.invoice_stuck`.
- **Disputes**: `disputes.amount_aud` is booked from the Stripe balance transaction (AUD settlement), else the order's AUD ratio, else FX; `GET /finance/disputes` `amount_aud` is always AUD. The ledger never takes non-AUD amounts.
- **Affiliate flags**: `GET /affiliates/flags` → `{ items: [{ id, name, email, code, status, orders, refunded, refund_rate_pct, same_network_orders, same_domain_orders, self_referral_blocked, reasons: ('refund_rate' | 'same_network' | 'same_email_domain' | 'self_referral')[] }] }` (only flagged affiliates).
- **SES events**: `POST /api/ses/events` (SNS HTTPS subscription, raw SNS JSON body) → 200 handled/ignored, 400 bad signature/cert URL/topic/stale, 503 cert fetch failed (SNS retries). Permanent bounce → subscriber `bounced`; complaint → `unsubscribed`; both set `customers.email_suppressed_at/_reason`. Env `SES_SNS_TOPIC_ARN` (optional, comma separated) pins the topic.
- **ACP**: a completion that finds a PaymentIntent already recorded on the session (`succeeded`/`processing`) reuses it instead of charging; 409 `payment_exists` if the session total changed since. Sessions stuck `in_progress` > 10 min are released by a background tick.
- **Webhooks**: `charge.succeeded` errors (Stripe retries) for up to 1 h if its order doesn't exist yet; after that the balance txn is stored unlinked and the nightly sync re-links by charge id.
- **IP truncation (S20)**: nightly, `login_events`, `orders.ip`, `affiliates.apply_ip`; `audit_log` is append-only so its IPs are kept (see SECURITY.md S20).


## Admin platform (2026-11-28) — roles, users, To-Do, data, socials, sessions, newsletter stats

All under `/api/admin` unless noted. Every mutation → `audit::record` in the same transaction.

### Admin users (superadmin, PLAN 19a)

| Method | Path | Body | Returns |
|---|---|---|---|
| GET | `/admins` | | `{ items: AdminRow[], me }` — `AdminRow = { id, email, name, role, status: 'invited' \| 'active' \| 'deactivated', totp_enabled, last_login_at, last_active_at, sessions, created_at, deactivated_at, invite_expires_at, invited_by }` (≤ 200) |
| POST | `/admins` | `{ email, name?, role }` | `{ ok, id, invite_expires_at, admin }` — creates an `invited` admin and emails a one-time set-password link `/admin/invite/:token` (48 h, SHA-256 at rest; dev without SES logs the email text incl. the link). 409 `admin_exists` |
| POST | `/admins/:id/resend-invite` | | `{ ok, invite_expires_at }` (earlier links stop working) |
| PUT | `/admins/:id` | `{ role?, name? }` | `AdminRow` — a role change revokes all that admin's sessions |
| POST | `/admins/:id/deactivate` · `/reactivate` | | `AdminRow` — deactivate revokes sessions + pending invites |
| POST | `/admins/:id/reset-2fa` | | `AdminRow` — clears the authenticator, revokes sessions; they re-enrol at next sign-in |
| GET | `/invite/:token` | *(public)* | `{ email, name, role }`; 404 if used/expired |
| POST | `/invite/:token` | *(public)* `{ password (≥ 12), name? }` | `{ ok, id, email, role, totp_enabled: false, totp_required }` + `ss_admin` cookie; one-time |

Errors: 409 `last_superadmin` (demoting/deactivating the last active superadmin — checked before 422 `self_change`), 422 `self_change` (own role / deactivate / 2FA reset), 422 `invalid_role`. Audit: `admin.invite`, `admin.invite_resent`, `admin.invite_accepted`, `admin.role_change`, `admin.update`, `admin.deactivate`, `admin.reactivate`, `admin.totp_reset`. `POST /login` refuses invited/deactivated accounts with the usual `invalid_credentials`.

### Dashboard To-Do (FINANCE 31–34)

- `GET /todo` → `{ items: [{ fingerprint, urgency: 'critical'|'high'|'normal'|'low', source, title, detail, issued_at, href, entity_type, entity_id, cleared: null | { action: 'dismiss'|'snooze', until, at, by } }], counts: { critical, high, normal, low }, cleared, computed_at }`. Sorted urgency → oldest. `counts` exclude cleared items. One `UNION ALL` query per role, cached 30 s (invalidated by the actions below). `fingerprint = source:entity_id:urgency`. `href` may be `mailto:` (contact messages).
- Sources: critical `dispute_due`\*, `order_flagged`, `webhook_failed`\*, `invoice_stuck`, `sale_loss`; high `refund_pending` (admins see only ≤ threshold, not repeat-flagged), `unshipped` (> 2 Sydney business days), `out_of_stock`, `acp_released`\*; normal `low_stock`, `operator_pending`, `affiliate_pending`, `contact_unanswered` (> 24 h), `po_overdue`, `sale_ending` (< 24 h), `affiliate_fraud` (self-referrals, 30 d); low `dead_stock` (monthly aggregate), `payout_unreconciled`\*, `post_overdue` (draft past its publish date), `commissions_payable`\* (monthly aggregate). \* superadmin only. Agent sources (decision 38) aren't built yet — each source is one static SQL branch in `api/src/routes/admin/todo.rs`.
- `POST /todo/:fingerprint/dismiss` → `{ ok, dismissal }` (Done) · `POST /todo/:fingerprint/snooze { days: 1|7 }` · `DELETE /todo/:fingerprint/dismiss` (restore). Dismissals are team-wide. 422 `invalid_fingerprint`, 403 for a source the caller can't see. Audit `todo.dismiss|snooze|restore`.
- `POST /todo/dismiss-all { fingerprints: string[] }` → `{ ok, dismissed, skipped }` and `POST /todo/restore-all { fingerprints }` → `{ ok, restored, skipped }` (1–500). Only fingerprints on the caller's live list (open for dismiss, cleared for restore) are touched — never "everything server-side". One audit row `todo.dismiss_all` / `todo.restore_all` with the list + count.

### Data (FINANCE 28–29, superadmin)

`GET /data/timeseries?metrics=a,b&from=YYYY-MM-DD&to=YYYY-MM-DD&grain=auto|hour|day|week|month&compare=prev|yoy&split=channel|collection|product|customer_type`

- `metrics` (1–4): `orders`, `revenue_gross`, `aov`, `units`, `new_customers`, `returning_customers` (from paid orders) · `revenue_net`, `gross_profit`, `contribution`, `net_profit`, `refunds` (ledger; same accounts as the P&L). Money = AUD cents.
- `from` omitted = earliest data (All Time); `to` defaults to today (Sydney). Auto grain: ≤ 2 d hour, ≤ 92 d day, ≤ 731 d week, else month. Caps: hour ≤ 14 d, day ≤ 731 d, week ≤ 3660 d. Buckets are Australia/Sydney wall time, gap-filled.
- `split` applies to order metrics only (ledger lines aren't tagged by channel/product → 422 `split_unsupported`; AOV/customer counts split by channel or customer type only). Top 5 keys + `Other`; compare reuses the same keys. Product/collection revenue = the item line's share of the order's AUD total.
- → `{ grain, tz, from, to, earliest, metrics, split, series: [{ metric, unit: 'aud'|'count', split: string|null, total?, points: [{ t: 'YYYY-MM-DDTHH:MM:SS', v }] }], compare: null | { kind, from, to, series }, totals: { [metric]: { value, compare, delta_pct, unit } } }`. 422 `invalid_metric|invalid_grain|invalid_split|invalid_compare|invalid_range|range_too_large`. No `finance_daily` rollup yet (DB rule 4: add when these queries exceed ~200 ms).

### Affiliate socials (FINANCE 30)

- `socials = { instagram?, tiktok?, youtube?, facebook?, x?, website?, followers?: { platform: number } }`, every link a canonical `https://` URL on a per-platform host allowlist (`@handle`, bare handle or profile URL accepted and normalised; `twitter.com` → `x.com`). 422 `invalid_social` (message names the platform), `socials_required`.
- `POST /api/affiliates/apply` accepts flat `instagram|tiktok|youtube|facebook|x|website` (or `socials`, or legacy `platform` + `handle`); ≥ 1 required. `audience` / `message` are stored in `affiliates.application`.
- Admin: `GET /affiliates` and `GET /affiliates/:id` rows carry `socials`, `application`, `created_at` (no more `platform` / `handle`); `PUT /affiliates/:id` accepts `socials`.
- Affiliate: `GET /api/affiliate/me` adds `socials`; `PUT /api/affiliate/socials { socials }` → `{ ok, socials }` (≥ 1 link, audited `affiliate.socials_update`).

### Sessions (SECURITY S21–S22)

- Admin sessions roll for `settings.sessions.admin_session_days` (default 30, 1–90) with optional `admin_idle_minutes` (5–1440, null = off); `GET/PUT /settings` expose flat `admin_session_days` and `admin_idle_minutes`. Each session row stores the account's `session_epoch` at creation; the lookup requires it to match, so a bump signs every session out instantly (implemented on the row rather than in the cookie — same effect, no cookie format change).
- Step-up: over-threshold refund approval, payouts mark-paid, every `/admins*` mutation, `PUT /settings` and forced sign-outs → 403 `step_up_required` unless a TOTP code was verified on this session in the last 12 h (accounts without TOTP only exist with `TOTP_ENFORCE=0`). `POST /step-up { code }` → `{ ok, valid_hours: 12 }` (422 `invalid_code`). `GET /me` adds `step_up_until`. An over-threshold `POST /orders/:id/refund` by a superadmin without a fresh code stays `pending` with `step_up_required: true`. The admin UI prompts for the code and retries automatically.
- `GET /sessions` → `{ admin_sessions, customer_sessions, customers_signed_in, admins: Session[], policy }`; `POST /sessions/revoke-customers { confirm: "SIGN OUT ALL CUSTOMERS" }`, `POST /sessions/revoke-admins { confirm: "SIGN OUT ALL ADMINS" }` (everyone but the caller) → `{ ok, sessions, accounts }`; 422 `confirm_mismatch`. `GET /admins/:id/sessions`, `POST /admins/:id/sign-out`, `GET /customers/:id/sessions`, `POST /customers/:id/sign-out` → `{ ok, sessions }`. `Session = { id (hash prefix), email?, created_at, last_seen_at, expires_at, user_agent, ip_net (/24 · /48), mfa_at?, last_auth_at?, current? }`. Audit `sessions.revoke_all_customers|revoke_all_admins`, `admin.sign_out`, `customer.sign_out`, `admin.step_up(_failed)`. All superadmin.
- Customers: 180-day rolling sessions; the token rotates at most daily (a new `ss_sid` Set-Cookie on any `/api` response; the old token keeps working for 2 minutes). `POST /api/account/addresses`, `DELETE /api/account/addresses/:id` and `POST /api/account/returns` → 403 `reauth_required` if the last password / magic-link proof on this session is > 15 min old; `POST /api/account/reauth { password }` → `{ ok }` (422 `invalid_credentials`; 422 `use_magic_link` for passwordless accounts — a fresh magic-link sign-in counts).

### Newsletter tracking + subscriber stats (FINANCE 60)

- Campaign sends get per-recipient tokens `<send id>.<HMAC-SHA256 prefix>` (key `SESSION_SECRET`). Links in the body are frozen on `campaigns.links` at send time and rewritten to `/api/e/c/:token?u=N`; a 1×1 pixel `/api/e/o/:token.gif` records opens (first open, count, `open_proxy` when the UA looks like Apple Mail Privacy Protection / an image proxy). Clicks record `campaign_clicks` (link index, /24 network, UA); scanner UAs and clicks < 2 s after sending are stored as `bot` and not counted. The redirect target is only ever link N of that campaign (our own URLs get `utm_source=newsletter&utm_medium=email&utm_campaign=<id8>`); anything invalid → home page. Responses carry `X-Robots-Tag: noindex`, `no-store`, are rate limited and return no data.
- Unsubscribe links carry `&s=<send token>` → `campaign_sends.unsubscribed_at` + `subscribers.unsubscribed_campaign_id` (fallback: latest send in 30 d). SES bounces / complaints mark the latest send in 7 d.
- `GET /campaigns` rows add `sends, delivered, opened, opened_human, unique_clicks, unsubscribes, bounces, revenue_aud, orders` (`opens` / `clicks` ratios are now ÷ delivered). Revenue = paid orders by a recipient within 7 days of their first human click.
- `GET /subscribers/stats?from&to` (both roles; default last 30 days) → `{ from, to, grain, subscribers: { confirmed, pending, unsubscribed, bounced }, period: { new, unsubscribed, net_growth, signups }, sends: { sent, delivered, opened, opened_human, unique_clicks, unsubscribes, bounces, complaints }, rates: { unsubscribe_pct, ctr_pct, ctor_pct, open_pct, open_human_pct, bounce_pct, complaint_pct }, revenue: { newsletter_aud, orders }, welcome: { signups, redeemed, rate_pct }, growth: [{ t, new, unsubscribed }], sources: [{ source, signups, confirmed }] }`.
