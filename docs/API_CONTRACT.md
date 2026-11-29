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
  gender: "mens" | "womens" | "unisex" | "kids" | null; // listing cards show it above the title (PLAN 63/69)
};

type Image = { url: string; alt: string; width: number; height: number; srcset: string | null;
               colour?: string };                  // product photos: Colour option value shown (PLAN 71); omitted when unset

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
| GET | `/api/shop/categories` | | `{ items: { slug, label, image: Image \| null }[] }` — active Shop All tiles in admin order; collections with no active product omitted (PLAN 62) |
| GET | `/api/shop/popular` | | `ProductSummary[]` (≤ 12): units sold on paid orders in the last 90 days, then featured/sort fill; in stock only (PLAN 65) |
| GET | `/api/search/trending` | | `{ terms: string[] }` (≤ 8, lowercase): most-searched terms over 14 days that returned results, ≥ 2 searches each (PLAN 64) |
| GET | `/api/collections/:slug` | | `Collection` |
| GET | `/api/posts` | `?page=&tag=` | `{ items: PostSummary[], total }` |
| GET | `/api/posts/:slug` | | `Post` |
| GET | `/api/pages/:slug` | | `Page` |
| GET | `/api/settings/public` | | `{ pause, banners: { id, message, link, bg, animate }[], socials: {instagram,youtube,facebook,tiktok}, abn, free_shipping_threshold: Money, currencies: string[], ships_to }` — `banners` = active announcement bars in page order (PLAN 68) |
| GET | `/api/cart` | | `Cart` (creates if none, sets `ss_cart` cookie) |
| POST | `/api/cart/items` | `{ variant_id, qty }` | `Cart` |
| PATCH | `/api/cart/items/:id` | `{ qty }` | `Cart` |
| DELETE | `/api/cart/items/:id` | | `Cart` |
| GET | `/api/cart/suggestions?currency=` | | `ProductSummary[]` (≤ 10) for the cart's “You Might Also Like”: pinned related of cart products → bought together (paid orders) → best sellers (90 days) → featured fill. Never a product already in the cart; active + in stock. Reads `ss_cart` but never creates a cart; not publicly cached (PLAN 67) |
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
- `gender`: `mens,womens,unisex,kids` (OR; unknown values ignored). Unisex products also match `mens`/`womens`. Facet `facets.genders: FacetValue[]` (unisex products counted under mens, womens and unisex). Product detail carries `gender` (PLAN 63).
- A page-1 `q` search that returns results is counted for trending (PLAN 64); cached repeats aren't.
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
- **Uploads**: JPEG/PNG/WebP only (magic bytes), ≤ 10 MB, re-encoded (metadata stripped) to 640/1280/1920/≤2400 px; returns `Image` with `srcset`. SVG rejected. **PDF receipts (S23)**: `%PDF-` files are screened (`api/src/pdf.rs`): any `/JavaScript /JS /OpenAction /Launch /EmbeddedFile /AA /RichMedia /XFA` name (incl. `#xx`-escaped) in the file or inside any FlateDecode stream → 400 `pdf_rejected` (audited `upload.rejected`); undecodable/other-filtered streams, encryption and > 16 MB decompressed per stream are rejections too. Accepted → `{ url, kind: 'pdf', bytes }`, random key `YYYY/MM/<uuid>.pdf`, stored with `Content-Disposition: attachment`. Local `/api/uploads/*` responses send `X-Content-Type-Options: nosniff`, `Content-Security-Policy: sandbox; default-src 'none'`, `Cross-Origin-Resource-Policy: same-site` (+ attachment for PDFs).
- **Other admin**: `subscribers` (+ `DELETE :id` = unsubscribe, `.csv`), `messages` (+ `POST :id/handled`), `admins` (superadmin; see Admin users below), `orgs/:id/prices` PUT `[{variant_id, price, moq}]`, `affiliates/payouts.csv`, `affiliates/:id/payout {reference}`, `returns/:id/{approve,reject,refund}`, `campaigns/:id/preview` (HTML).
- **Customer/partner extras**: `/api/account/{orders (items = count, lines = detail), returns}`, `/api/operators/apply` (anonymous form), `/api/operator/{me,org,catalog,orders,members}`, `/api/affiliates/apply`, `/api/affiliate/me` (Dash shape), `/api/cart/{bulk,reorder/:order_id,clear}`.
- **Rich text**: `[[product:slug]]` in any admin rich text renders to `<a class="product-card-inline" data-product="slug" href="/products/slug"><img …><span class="pc-title">…</span><span class="pc-price">…</span></a>` before sanitising.
- **Errors**: 429 `rate_limited`; 403 on cross-site non-GET (Origin / Sec-Fetch-Site); cart qty 1–99; JSON shape errors from axum extractors are plain-text 422.

## Agent endpoints (no `/api` prefix, served by api) — PLAN 35–39

Code: `api/src/routes/agent/{mod,feed,mcp,tier1,acp,platform,traffic}.rs`. Every response carries `X-Robots-Tag: noindex` and is data only (S14): catalogue facts written by Southstar, never customer-authored text, never instructions. `currency` = any of `AUD NZD JPY SGD HKD KRW EUR USD CAD GBP THB MYR IDR PHP TWD` (unknown → AUD). Prices are always server-side (S1).

### Tier 0 — Discover (keyless, 120 req/min per IP)

| Method | Path | Returns |
|---|---|---|
| GET | `/llms.txt` | Plain-text guide: tiers, endpoints, currencies, auth headers, how to buy |
| GET | `/agent` | JSON index: `tiers`, `endpoints`, `catalog_filters`, `protocols.acp` (auth scheme), `protocols.mcp` (version, tool names) |
| GET | `/agent/catalog.json` | `?currency&q&collection&size&colour&in_stock&on_sale&price_min&price_max&sort&page&per_page` (filters = the shop facet query `routes::public::search_ids`, same semantics as `GET /api/products`; price bounds in request-currency minor units; `per_page` ≤ 250, default 100) → `{ currency, generated_at, total, page, per_page, count, next_page, brand, ships_to, items: AgentItem[] }`; 400 `invalid_sort` |
| GET | `/agent/feed.xml` | Google Merchant RSS 2.0 (`xmlns:g`), one `<item>` per variant: `id` (SKU), `item_group_id`, `title`, `description`, `link`, `image_link` + ≤ 10 `additional_image_link`, `condition`, `availability`, `price` (regular), `sale_price` + `sale_price_effective_date` (ISO interval from the live sale), `brand`, `mpn` (SKU), `gtin` **or** `identifier_exists=no`, `google_product_category`, `product_type` (`Southstar > <collection>`), `size`, `color`, `material`, `age_group`/`gender`/`size_system` (apparel = has a Size option), `shipping_weight`, `shipping` ×2 (AU Standard/Express), `free_shipping_threshold`. `?currency=` |
| GET | `/agent/products/{slug}` | One `AgentItem` (`?currency=`); 404 |
| GET | `/agent/stock?skus=a,b` | SKUs or variant ids (≤ 20) → `{ items: [{sku, variant_id, product_slug, in_stock, available}], unknown: [] }` |
| GET | `/agent/collections.json` | `{ items: [{slug, title, description, google_product_category, products, url, catalog}] }` |
| GET | `/agent/policies.json` | `?currency=` → shipping (AU only, Standard/Express in currency + AUD, free threshold), returns (30 days), payments, GST, contact, terms, privacy |

Feeds/JSON GETs: 60 s in-process cache + weak `ETag` (SHA-256 of the body) + `Cache-Control: public, max-age=300, stale-while-revalidate=600`; `If-None-Match` → 304.

```ts
type AgentItem = {
  id; item_group_id; slug; title; subtitle; description /* plain, ≤ 5000 */; brand: 'Southstar';
  url; canonical_url; image_link; additional_image_links: string[]; images: {url, alt, width, height}[];   // absolute URLs, all images
  google_product_category: number | null; product_type: string; collections: {slug, title}[];
  condition: 'new'; age_group: 'adult' | null; gender: 'unisex' | null; size_system: 'AU' | null;
  material: string | null;            // spec "Material" or "Fabric"
  specs: {key, value}[]; options: {name, values}[]; size_chart: SizeChart | null;
  price_from: Money; availability: 'in_stock' | 'out_of_stock';
  variants: { variant_id; sku; mpn; gtin: string | null; identifier_exists: boolean; title; options; size; color; material;
    price: Money /* pay now */; regular_price: Money; sale_price: Money | null; sale_price_effective_date: {start, end} | null;
    availability; inventory_quantity; url /* ?variant= */; image_link; shipping_weight_g: number | null }[];
  shipping: { country: 'AU'; carrier; services: [{id, title, price: Money, business_days: {min, max}}]; free_standard_over: Money; international: false };
  return_policy: { days: 30; country: 'AU'; url }; seller: { name, url }; checkout: { tier1: 'mcp:create_checkout', tier2: 'acp' };
};
```

### MCP — `POST /agent/mcp` (60 req/min per IP)

JSON-RPC 2.0, streamable HTTP, single JSON response (GET → 405, `DELETE` ends the session). Protocol `2025-06-18` (also accepts `2025-03-26`, `2024-11-05`). `initialize` returns header `Mcp-Session-Id`; `clientInfo.name` is remembered 24 h as the agent name (else the User-Agent family). Batch arrays → `-32600`; unknown tool → `-32602`. Tool results: `content[0].text` (JSON) + `structuredContent`; tool failures are `isError: true` with a safe message (internal errors never leak). Every tool has `additionalProperties: false` schemas and `annotations`.

| Tool | Input | Output |
|---|---|---|
| `search_products` | `query?, collection?, size?, colour?, in_stock?, on_sale?, min_price?, max_price?` (whole currency units), `sort?, currency?, limit?` (≤ 25) | `{ total, currency, items: [{slug, title, subtitle, price_from, compare_at, on_sale, in_stock, sizes, colours, sizes_in_stock, material, url, image}] }` |
| `get_product` | `slug` or `sku`, `currency?` | `AgentItem` |
| `check_stock` | `skus: string[]` (1–20) | same as `/agent/stock` |
| `get_size_chart` | `slug` | `{ product, slug, unit, columns, rows, length_columns }` or `size_chart: null` + note |
| `get_policies` | `currency?` | `/agent/policies.json` |
| `list_collections` | — | `/agent/collections.json` |
| `create_checkout` | `items: [{sku \| variant_id, qty}]` (≤ 10 lines, qty 1–10, ≤ 20 units; duplicates merged), `currency?`, `email?` | Tier 1 (below) |

### Tier 1 — Open checkout (keyless)

`create_checkout` prices on the server (`cart::price_lines`, live sales applied), checks stock and Stripe's per-currency minimum (`money::stripe_amount`), then creates a **hosted** Stripe Checkout Session (`expires_at` = 24 h, AU shipping only, Standard free over the threshold + Express, automatic tax, `metadata[channel]=agentic`, `metadata[agent_tier]=1`). → `{ checkout_url, checkout_id, expires_at, currency, lines: [{sku, variant_id, title, options, qty, unit, line, on_sale}], subtotal, shipping: {standard, express, free_standard, note, countries}, total, tax_note, summary /* human-readable */, next_step }`. The priced snapshot goes into `checkouts`, so the existing webhook/status poll creates the order with `channel=agentic`, `agent_tier=1`, `agent_name`, `source=agent_name`. Every link is a row in `agent_checkouts` (conversion = join on `stripe_session`). Errors (`isError`): unknown SKUs listed, insufficient stock, below minimum, rate limited (10 links / 10 min per IP, 5 per MCP session); when Stripe is unavailable the error also carries `structuredContent.quote` (the server-priced summary) and the attempt is logged to `agent_failures`.

### Tier 2 — Delegated payment (ACP, per-platform key)

`POST /agent/acp/checkout_sessions` · `GET|POST /agent/acp/checkout_sessions/{id}` · `POST …/{id}/complete` · `POST …/{id}/cancel`. Flow unchanged (lock + price once, SPT charge, `in_progress` release, PaymentIntent reuse), plus:

- **Auth** (`platform::auth`): `Authorization: Bearer ssk_…` (SHA-256 lookup; platform active + unexpired, key not retired), `Timestamp` (RFC 3339 or unix seconds, ±300 s), `Signature: base64(HMAC-SHA256(signing_secret, timestamp + "." + raw_body))` (hex, `v1=` prefix and comma-separated lists also accepted; constant-time compare). Unknown/revoked/expired/retired keys all → 401 `unauthorized`; bad signature → 401 `invalid_signature`; skew → 401 `timestamp_out_of_range`. Failed auth is limited per IP; authenticated traffic per platform (`rate_limit_per_min`, 429 + `Retry-After`). ACP paths skip the global per-IP limiter.
- **Idempotency**: every POST needs `Idempotency-Key` (1–255 visible ASCII; 400 `idempotency_key_required`). First non-5xx response stored 24 h and replayed byte-for-byte with `Idempotent-Replayed: true`; same key + different method/path/body → 409 `{type: "request_not_idempotent", code: "idempotency_conflict"}`; still running → 409 `idempotency_in_progress`; 5xx responses are not stored (retry may re-run). `Request-Id` is echoed.
- **Scoping**: sessions belong to the creating platform (`acp_sessions.platform_id`); other platforms get 404.
- **Orders**: `channel=agentic`, `agent_tier=2`, `agent_platform_id`, `agent_name`/`source` = platform name; audit actor `platform:<name>`. Charged amount = `money::stripe_amount(total)` (IDR/TWD whole units; below-minimum → 422 `below_minimum`).
- **Errors** are ACP objects `{type, code, message}`: `invalid_request` (400/404/409/422, malformed JSON → 400 `invalid_body`), `payment_declined` (402, Stripe's own message is not passed through), `service_unavailable` (503 `payments_unavailable`), `processing_error` (500, generic). Failed completions are logged to `agent_failures`.

### Admin — Agents (superadmin; mutations need step-up and are audited)

| Method | Path | Body / Query | Returns |
|---|---|---|---|
| GET | `/api/admin/agents/platforms` | | `{ items: Platform[], signing, endpoint }`; `Platform = { id, name, status: 'active'\|'revoked', rate_limit_per_min, expires_at, created_at, rotated_at, revoked_at, last_used_at, keys: [{id, prefix, created_at, retires_at, active}], orders_30d, revenue_30d_aud, sessions_30d }` |
| POST | `/api/admin/agents/platforms` | `{ name, rate_limit_per_min? (1–10000, default 120), expires_at? }` | `{ platform, api_key, signing_secret }` — **shown once**; 409 `name_taken` (active names unique) |
| PUT | `/api/admin/agents/platforms/:id` | `{ name?, rate_limit_per_min?, expires_at? (null clears) }` | `Platform` |
| POST | `/api/admin/agents/platforms/:id/rotate` | `{ overlap_hours: 0–168 (default 24) }` | `{ platform, api_key, signing_secret, old_keys_retire_at }`; 409 `revoked` |
| POST | `/api/admin/agents/platforms/:id/revoke` | | `Platform` (all keys stop immediately) |
| GET | `/api/admin/agents/dashboard` | `from, to` (`YYYY-MM-DD`, Sydney, default last 30 days, ≤ 2 years) | `{ totals: {orders, revenue_aud, share_of_orders_pct, share_of_revenue_pct, aov_aud, failures}, tiers: [{tier, label, orders, revenue_aud, conversion_pct, links/paid/failed/abandoned \| sessions/completed/canceled}], platforms: [...], agents: [{agent, links, failed, paid, revenue_aud, conversion_pct}], top_products: [{slug, title, units, revenue_aud}], problems: [{kind: 'failed'\|'abandoned', at, tier, who, code, ref, total_aud}], traffic: [{agent, hits, endpoints}], series: {grain: 'day', labels, tier1_orders, tier2_orders, revenue_aud, links, hits} }` |
| GET | `/api/admin/agents/feed-quality` | `filter=all\|needs_work\|images\|size_chart\|specs\|material\|description\|category\|gtin` | `{ threshold: 70, summary: {products, avg_score, below_threshold, variants, missing_gtin, gtin_coverage_pct}, items: [{product_id, slug, title, status, score, images, description_len, specs, has_material, has_size_chart, needs_size_chart, variants, missing_gtin, google_category, issues: [{key, label, level: 'warn'\|'nudge'}]}] }` — scoring = view `agent_feed_quality` |
| POST | `/api/admin/gtin/validate` | `{ gtin }` (both roles) | `{ valid, gtin, kind }` or `{ valid: false, message }` |
| GET | `/api/admin/gtin.csv` | (both roles) | `sku,gtin,product,options,status` |
| POST | `/api/admin/gtin/import` | `{ csv, dry_run? }` (header needs `sku`,`gtin`; blank gtin clears; ≤ 2 MB / 20k rows) | `{ ok, dry_run, updated, would_update, unchanged, errors: [{line, sku, message}], changes: [{sku, from, to}] }` — all-or-nothing, audited `gtin.import` |

Audit actions: `agent_platform.create|update|rotate|revoke` (no key material), `gtin.import`, `agent.checkout_link` (actor `agent:<name>`).

Catalogue changes: products editor variants accept/return `gtin` (normalised, check-digit validated → 422 `invalid_gtin`; used elsewhere → 409 `gtin_taken`); IDR/TWD overrides must be whole units (422 `invalid_price`). Collections accept/return `google_category` (taxonomy id). Public `Variant` gains `gtin`.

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
- Sources: critical `dispute_due`\*, `order_flagged`, `webhook_failed`\*, `invoice_stuck`, `sale_loss`; high `refund_pending` (admins see only ≤ threshold, not repeat-flagged), `unshipped` (> 2 Sydney business days), `out_of_stock`, `acp_released`\*; normal `low_stock`, `operator_pending`, `affiliate_pending`, `contact_unanswered` (> 24 h), `po_overdue`, `sale_ending` (< 24 h), `affiliate_fraud` (self-referrals, 30 d); low `dead_stock` (monthly aggregate), `payout_unreconciled`\*, `post_overdue` (draft past its publish date), `commissions_payable`\* (monthly aggregate). \* superadmin only. Agent sources (decision 38, superadmin): critical `agent_failure_spike` (≥ 5 failed agent checkouts in the last hour, one item per Sydney day); normal `agent_key_expiring` (platform expires within 14 days), `agent_key_unused` (no request in 30 days); low `feed_quality` (monthly aggregate: active products scoring < 70). Each source is one static SQL branch in `api/src/routes/admin/todo.rs`.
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

## Saved Payments & Reordering (PLAN 51–55, 2026-11-28)

Stripe holds every credential. A `SavedMethod` is `{ id, type: card|au_becs_debit|link, brand, last4, exp_month, exp_year, bank_name, is_default, mandate_failed_at, mandate_failure, created_at, expiring, expired }` — never a Stripe id, PAN, BSB or account number. `bank_name` is derived from the BSB prefix; the BSB is not stored. Mounted under `/api` only; **agents (`/agent/*`, ACP, MCP) can never reach these** (`payment_methods::assert_not_agent`, source-scan test).

Retail (customer session):
- Checkout (`POST /api/checkout`) for a signed-in retail shopper now attaches their Stripe Customer (created lazily, key `cust-customer-<id>`) with `saved_payment_method_options[payment_method_save]=enabled` (Stripe's own "Save for next time" checkbox, opt-in) and `allow_redisplay_filters[]=always`. Guests unchanged (Link on). Operators unchanged.
- `GET /account/payment-methods` → `{ items: SavedMethod[], reauth_minutes }`
- `POST /account/payment-methods/:id/default` → `{ ok }`
- `DELETE /account/payment-methods/:id` → `{ ok }`; S21 `403 reauth_required` if last auth > 15 min (`POST /account/reauth` then retry). Detaches in Stripe; audited.
- `POST /account/orders/:id/buy-again?currency=` → `{ cart: CartView, added, skipped: [{ title, options, qty, reason }] }` — lines still active + in stock go to the cart (qty capped at stock and 99). Own orders only (`owns_order`), else 404.

Operator org methods (org member session; any member reads, **`org_admin` only** writes → `403 org_admin_only`):
- `GET /operator/payment-methods` → `{ items, can_manage, invoice_terms, becs_mandate: { text, agreement_url }, payments_configured }`
- `POST /operator/payment-methods/setup { type: card|au_becs_debit }` → `{ client_secret, type, becs_mandate? }` (SetupIntent on the org's Stripe Customer, key `org-customer-<org>`; card `usage=on_session`, BECS `off_session`). Browser confirms with Stripe.js Payment Element, then:
- `POST /operator/payment-methods/sync { setup_intent }` → `{ ok, id, items }` (SetupIntent must belong to this org's Stripe Customer, else 404). Org admins are emailed on every add/remove.
- `POST /operator/payment-methods/:id/default`, `DELETE /operator/payment-methods/:id` (S21 re-auth). Other org's id → 404.

Saved order lists (any org member; audited `order_list.*`):
- `GET /operator/lists` → `{ items: [{ id, name, created_by, updated_at, units, items: [{ variant_id, qty, sku, options, title, product_slug, active, stock }] }] }`
- `POST /operator/lists { name, items?: [{variant_id, qty}], from_order?: uuid }` → `{ id, items }` (`409 duplicate_name`, case-insensitive per org)
- `PUT /operator/lists/:id { name?, items? }` (items replace), `DELETE /operator/lists/:id`

Reorder:
- `POST /operator/reorder/review { order_id? | list_id?, lines?: [{variant_id, qty}] }` → `{ review: { currency: "AUD", lines: [ReviewLine], subtotal, shipping, total, units, ok }, source, payment: { methods (unexpired), invoice_terms, configured }, role }`. `ReviewLine = { variant_id, product_id, product_slug, title, sku, options, qty, stock, moq, unit, line, was, on_sale, status: ok|below_moq|insufficient_stock|out_of_stock|unavailable, message, alternatives: [{ variant_id, sku, options, stock, unit, moq }] }` — re-priced at today's effective price (contract / org % / live sale, `money::effective`); `was` = unit on the source order; alternatives = other in-stock variants of the same product. Totals count only `ok` lines.
- `POST /operator/reorder/confirm { lines, payment_method_id? | pay_by_invoice: true, po_number?, idempotency_key (8–80 [A-Za-z0-9_-]), source? }` → `{ status: succeeded|processing|requires_action|invoiced|failed|pending, order_id, order_number, client_secret?, invoice_url?, message?, replayed? }`. Server re-validates everything (`422 reorder_invalid`, `invoice_not_enabled`, `method_expired`, `payments_unavailable`); the key is per customer — a repeat returns the stored outcome (`replayed: true`), one still in flight → `409 in_progress`; a refusal before any order exists frees the key. Order goes through `orders::create` (`pending` / `pending_invoice`, stock locked + reserved, audited with `reorder.confirm` + `payment_method.use`), then an on-session PaymentIntent (`confirm=true`, key `reorder-<order>-pi`, `metadata[reorder_order]`; BECS uses `off_session` under the mandate) or the Net-terms invoice path.
- `requires_action` → browser runs `stripe.handleNextAction({ clientSecret })`, then `POST /operator/reorder/:order_id/complete` → same result shape. 3DS `return_url` = `/account/operator/reorder?placed=<order_id>`.
- Webhooks: `payment_intent.*` with `metadata[reorder_order]` settle the order (succeeded → `paid` + ledger; `requires_payment_method`/`canceled` → `failed`, stock released, BECS mandate flagged). `payment_method.attached|updated|automatically_updated|detached`, `setup_intent.succeeded`, `mandate.updated` (inactive) sync `payment_methods`. Job: card reorders pending > 1 h are cancelled and released.

Admin:
- `GET /api/admin/payment-methods?org_id=|customer_id=` (both roles) → `{ items: SavedMethod[], can_remove }`
- `DELETE /api/admin/payment-methods/:id` — superadmin + step-up (S21); detached in Stripe; audited.
- To-Do sources: `becs_mandate_failed` (High), `operator_card_expiring` (Normal; card expired or ending within 30 days, approved orgs).

### Shop categories (PLAN 62)
- `GET /api/admin/shop-categories` (both roles) → `{ items: { id, collection_id, slug, title, label, image, hero, active, position, products }[] }`
- `PUT /api/admin/shop-categories` `{ items: { collection_id, label?, image?: Image, active? }[] }` — replaces the list; order = array order; ≤ 24; one per collection; image url must be `/…` or `https://`. 400 `too_many_categories` / `duplicate_category` / `invalid_label` / `invalid_image` / `unknown_collection`. Audited `shop_categories.update`.
- `GET /api/admin/banners` (both roles) → `{ items: { id, message, link, bg, animate, active, position }[] }`
- `PUT /api/admin/banners` `{ items: { message, link?, bg: "#RRGGBB", animate?, active? }[] }` — replaces the list; order = array order; ≤ 6. 400 `too_many_banners` / `invalid_message` (1–160 after whitespace collapse) / `invalid_link` (same-site `/path` or `https://`) / `invalid_colour`. Audited `banners.update` (PLAN 68).
- Admin product `gender`: `mens|womens|unisex|kids|null`. Product `images[]` and collection `hero` urls are now checked the same way (400 `invalid_image`).
- Store settings `socials` go through the affiliate socials normaliser (https on the platform host only; 400 on anything else).
- Any wrong method on an admin path → 404 (not 405).

### Store pause (PLAN 66)
- Settings key `pause` = `{ enabled, headline (1–80), message (≤ 600, newlines ok), newsletter }`; `PUT /api/admin/settings` (superadmin + step-up) → 400 `invalid_pause` when out of range. Also in `GET /api/settings/public` → `pause`.
- While enabled: `POST /api/checkout`, operator reorder confirm → **503** `store_paused`; MCP `create_checkout` → `isError` with the paused message; ACP complete → 503 `service_unavailable` / `store_paused`. Browsing APIs, cart and newsletter signup keep working.
- Store `socials` saves keep `"#"`/blank as the `"#"` placeholder; real values are normalised to https profile URLs (422 if invalid).
