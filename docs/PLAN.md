# Southstar — Plan & Locked Decisions

Coastal/marine apparel e-commerce (AU-first). Self-hosted. Priorities: **design, SEO, agent support**.

## Locked decisions (grill 2026-11-28)

| # | Topic | Decision |
|---|---|---|
| 1 | Repo | `southstar/` monorepo: `web/` SvelteKit, `api/` Rust (Axum + sqlx), Postgres 16 |
| 2 | Market | Ship AU only at launch. Generic catalogue: product → variants → option values (apparel size×colour, dry bags litres×colour) |
| 3 | Currency | AUD base price + optional per-currency override per variant. Missing override → FX convert + "nice" rounding. Supported: AUD NZD JPY SGD HKD KRW EUR USD CAD GBP. Geo/Accept-Language default + switcher. Non-AU shipping address → checkout blocked, "Contact us" form (stored + emailed) |
| 4 | Payments | Stripe Embedded Checkout (Checkout Sessions), Afterpay, Link, Apple/Google Pay, Stripe Tax (GST). Stripe ACP (Agentic Commerce Protocol) for agents |
| 5 | Auth | Admin `/admin`: argon2 + optional TOTP, roles `owner/editor/fulfilment`, cookie sessions in PG, `api create-admin` CLI. Customers: accounts (password or magic link) + guest checkout |
| 6 | Operators = **B2B** | “Operator” in code/DB/API (`orgs`, `/api/operator/*`, `/admin/operators`) means **any B2B account**: commercial operators (charters, tours, sailing schools, marine services) **and retailers/stockists** buying for resale. One portal and one flow for all of them — same apply form (business type incl. Retailer / Stockist), approval, contract pricing, MOQ, bulk grid, saved lists/reorder, invoice terms. Customer-facing copy says “Commercial Accounts” / B2B, never “operator” only. Commercial operator orgs: apply → admin approve. Multi-user org (`org_admin`, `buyer`). Contract price list or org-wide % discount, MOQ. Bulk size×qty grid, reorder. Pay by card or invoice (Net terms via Stripe Invoicing, admin-enabled per org). No custom/branded work, no RFQ |
| 7 | Affiliates | Apply via `/affiliates` → approve. Code + `?ref=` link (30-day cookie). Buyer discount default 10%, commission default 10% net, per-affiliate. 30-day hold → payable. Dashboard. Payout = monthly CSV + manual bank transfer |
| 8 | Newsletter | Built-in, AWS SES. Block composer in admin, preview/test/schedule, segments (all/customers/operators/affiliates), double opt-in, one-click unsubscribe (`List-Unsubscribe`), Spam Act compliant. Popup: 8s or 50% scroll, 14-day dismiss, never after signup, never on checkout/admin/agent. Welcome = 10% first-order code. Footer form too |
| 9 | Discount codes | Admin CRUD. % / fixed / free shipping, min spend, start/end, total + per-customer limits, scope (all/products/collections), first-order-only, exclude-sale-items flag. **One code per order** (welcome/affiliate/admin mutually exclusive). Operators cannot use codes. Affiliate cookie still earns commission even if another code used |
| 10 | Design | White `#FFFFFF`, ink `#0A0A0A`, greys `#F4F4F2` `#8A8A86`, accent **signal orange `#FF4F1F`** (sale, focus, cart badge, one small footer star). **Font: Poppins** only (headings tight uppercase; labels/prices/specs tabular-nums). Helvetica considered — licensing cost; parked. Star used sparingly — favicon (white tile, ink star) + footer mark; never on images. Self-hosted fonts. **All animations < 300ms** (150–250ms ease-out), respect `prefers-reduced-motion` |
| 11 | Hosting | Lightsail Sydney: 2GB instance (Docker Compose: `web`, `api`, `caddy`), managed PG16, object storage bucket + CDN for images, SES. GH Actions → GHCR → ssh `compose pull && up -d`. ~US$30/mo |
| 12 | Content editor | Tiptap (JSON + sanitised HTML). Blocks: heading/text/list/quote/image (alt required)/YouTube/product card. Per-post SEO fields, scheduled publish, RSS, sitemap. Products: same editor + spec table (key/value) |
| 13 | IA | Blog = **Journal**. Header **solid white always** (hairline border). Home = **big blocky** hard-edged image grid: hero → 2-up (Fishing, Sailing) → Popular Right Now product carousel (PLAN 65; was full-width Journal) → 3-up (Gear, Shop All, Commercial Accounts) → ink newsletter block. No curated picks section. Footer: newsletter, Shop/Help/Company (incl. Commercial Accounts), Instagram/YouTube/Facebook/TikTok, payment marks (Visa, Mastercard, Amex, Apple Pay, Google Pay, PayPal, Afterpay, Link), currency, "Copyright © YEAR Southstar" (no ABN in footer), legal row (Terms & Conditions, Privacy Policy, Shipping, Returns). Domain placeholder `southstar.com.au`. Header 42 px; currency switchers show inline-SVG flag + code. **Shop/collections**: filters live in the URL (collection, size, colour, price, in stock, on sale, sort), server-side via `/api/products` with SQL facet counts; sidebar ≥ 1024 px, drawer below. **Product page**: ≤ 5-image carousel (thumbs, swipe, arrow keys, desktop 2× hover zoom, click → fullscreen lightbox) · buy box (size buttons with sold-out strike, colour swatches, Size Chart modal with cm/in) · tabs (Details, Specifications, Size & Fit, Shipping & Returns; accordion on mobile) · You May Also Like (4: pinned → co-purchased → same collection) |
| 14 | Attribution | First + last touch (utm_*, ref, referrer, landing) stored per session → order. Channels: TikTok, Instagram, YouTube, Facebook, AI Assistant (chatgpt.com, perplexity.ai, claude.ai, gemini, copilot), Agentic (ACP/agent route), Organic Search, Affiliate, Newsletter, Direct. Admin dashboard + CSV |
| 15 | Shipping/returns | AusPost. Standard $9.95 (free ≥ $150 AUD), Express $14.95, editable. Operator rate separate. Manual tracking entry → email. Returns 30 days: request → approve → Stripe refund, reverse commission |

| 16 | Admin visibility | `/admin` only reachable by typing URL: no links anywhere, not in sitemap/robots.txt, `X-Robots-Tag: noindex, nofollow` + `no-store`. Unauthed `/api/admin/*` → 404. Login rate-limited |
| 17 | Audit log | Append-only `audit_log` (actor, action, entity, before/after jsonb, ip, UA). Every admin mutation + logins + system/agent orders, written in same tx. `/admin/audit` (owner) with filters, diff view, CSV; per-entity History panel |
| 18 | Stubs | No domain/socials/ABN yet → `southstar.com.au`, `#`, placeholder ABN, all editable in admin settings |
| 19a | Admin roles | **Two roles only**: `superadmin` (everything incl. finance, data, audit, settings, admin users, webhooks, refund approval > threshold, 2FA resets) and `admin` (catalogue, size charts, journal/pages, sales, discounts, newsletter, orders/returns ≤ threshold, inventory/POs, customers, affiliates, operators). Migration: owner→superadmin; editor/fulfilment/finance→admin. 2FA mandatory both. `/admin/users` (superadmin): invite by email (one-time set-password link), change role, deactivate, reset 2FA; last active superadmin can't be demoted/deactivated. Sidebar: collapsible groups with icons (Overview, Catalogue, Sales & Marketing, Orders, Partners, Finance & Data, System), open state remembered, role-filtered. *Built 2026-11-28:* Data sits under Overview and Finance has its own group; invites are `invited` admins with a 48 h one-time link; the last-superadmin guard (409) is checked before the self-change guard; Superadmin also owns Sessions (S22) |

Naming: "ACP" in code = **Agentic Commerce Protocol** only. Admin panel = `admin`.

## Agentic commerce

Hidden from humans (no nav links, `noindex` on HTML, not in human sitemap), discoverable by agents:

- `/llms.txt` — describes store + points to `/agent`.
- `/agent` — JSON index (catalog, policies, endpoints). `/agent/catalog.json` (products, variants, prices per currency, stock, specs, canonical URLs), `/agent/policies.json`.
- `/agent/acp/*` — ACP checkout endpoints (create/update/complete/cancel checkout session) per Stripe/OpenAI ACP spec; payment via Stripe Shared Payment Token.
- `/agent/mcp` — MCP (streamable HTTP) tools: `search_products`, `get_product`, `check_stock`, `create_checkout`.
- schema.org `Product`/`Offer`/`AggregateOffer`/`Organization`/`BreadcrumbList`/`BlogPosting` JSON-LD on every human page.
- `robots.txt` allows `GPTBot`, `OAI-SearchBot`, `ClaudeBot`, `PerplexityBot`, `Google-Extended`; disallows `/account`, `/checkout` (not `/admin` — listing it would reveal it; admin relies on noindex headers).
- Orders via agent → channel `agentic`.

## Data model (Postgres)

See `api/migrations/`. Core tables:

- `admins`, `admin_sessions`, `admin_invites`, `todo_dismissals`
- `customers`, `customer_sessions`, `magic_links`, `addresses`
- `orgs` (operator), `org_members`, `org_prices`
- `products`, `product_options`, `variants`, `variant_prices` (currency overrides), `product_images`, `collections`, `collection_products`
- `fx_rates`
- `posts` (journal), `pages` (about etc.)
- `discount_codes`, `discount_redemptions`
- `affiliates`, `affiliate_commissions`, `affiliate_payouts`
- `subscribers`, `campaigns`, `campaign_sends`
- `carts`, `cart_items`, `orders`, `order_items`, `returns`
- `visits` (attribution), `contact_messages`, `settings` (k/v jsonb)

## API surface (Rust, mounted at `/api`)

Public: `GET /api/products`, `/api/products/:slug`, `/api/collections/:slug`, `/api/posts`, `/api/posts/:slug`, `/api/pages/:slug`, `/api/fx`, `POST /api/cart*`, `POST /api/checkout`, `POST /api/subscribe`, `GET /api/subscribe/confirm`, `GET /api/unsubscribe`, `POST /api/contact`, `POST /api/visit`, `POST /api/stripe/webhook`.
Customer: `/api/account/*`. Operator: `/api/operator/*`. Affiliate: `/api/affiliate/*`.
Admin: `/api/admin/*` (products, collections, posts, pages, discounts, affiliates, orgs, orders, returns, subscribers, campaigns, settings, analytics, uploads).
Agent: `/agent/*` proxied straight to api.

## Phases

1. **Foundation** — repo, docs, compose, migrations, API skeleton, storefront shell + design system, home/shop/product/journal/about. ← *this commit*
2. Cart + Stripe checkout + webhooks + orders + emails.
3. Admin: products/collections/posts/discounts/newsletter.
4. Accounts, operators, affiliates.
5. Agent route: catalog feed, ACP, MCP.
6. Analytics dashboard, returns, polish, Lighthouse ≥ 95.

## Agent tiers (locked 2026-11-28) — main mission: agentic purchases

| # | Topic | Decision |
|---|---|---|
| 35 | Tier 0 Discover | No key. `/llms.txt`, `/agent`, `/agent/catalog.json` (+ Google-compatible feed `/agent/feed.xml`), search/stock/price-in-currency/policies/size charts via REST + MCP read tools. Per-IP rate limit. Must stay keyless for discoverability |
| 36 | Tier 1 Open checkout | No key. Public MCP `/agent/mcp` tool `create_checkout` builds server-priced cart → returns Stripe Checkout **payment link**; human pays. Orders tagged channel `agentic`, tier 1, agent name from `User-Agent`/MCP clientInfo. Per-IP + per-session limits |
| 37 | Tier 2 Delegated payment | **Per-platform API key** (ACP: `Authorization: Bearer`), request signature verification (HMAC over body + timestamp, per-platform signing secret), `Idempotency-Key` required, payment via Stripe Shared Payment Token (scoped, single-use, amount-capped). Orders tagged tier 2 + platform |
| 38 | Agents admin | Superadmin `/admin/agents`: platform keys (create → shown once, hashed at rest, rotate with overlap window, revoke, per-platform rate limit, last used), signing secrets; dashboard: orders/revenue/conversion by platform + tier, tier-1 link→paid rate, top agent products, failed/abandoned agent checkouts; **feed quality** page (missing GTIN/images/size chart/specs/descriptions, per product). To-Do items: agent checkout failure spike, unused/expiring key |
| 39 | GTIN | Optional `gtin` per variant (GTIN-8/12/13/14, check digit validated, unique). In agent catalog + feed; empty → `identifier_exists: no`. Feed quality shows missing count as a nudge. GS1 Australia when wholesale/marketplaces planned |
| 40 | Admin MCP | **Parked.** Revisit later (read-only first, personal access tokens → OAuth) |

*Built 2026-11-29 (35–39):* migration `0009_agentic_commerce.sql`. Tier 0 adds `/agent/feed.xml` (Google Merchant RSS, one item per variant), `/agent/products/{slug}`, `/agent/stock`, `/agent/collections.json`; `/agent/catalog.json` filters reuse the shop facet SQL; feeds carry weak ETag + `Cache-Control`. `collections.google_category` (taxonomy id; a product uses its most specific collection category; demo collections seeded). MCP read tools: `search_products`, `get_product`, `check_stock`, `get_size_chart`, `get_policies`, `list_collections`. Tier 1 `create_checkout` returns a **hosted** Stripe Checkout link (24 h); conversion tracked in `agent_checkouts`. Tier 2: `agent_platforms` + `agent_platform_keys` (one row per key/secret pair → rotation overlap = `retires_at`), signature `base64(HMAC-SHA256(secret, timestamp + "." + body))`, `agent_idempotency` (24 h). Orders gain `agent_tier`, `agent_platform_id`, `agent_name`. Admin **Agents** sidebar group: Agent Dashboard, Platforms, Feed Quality (score view `agent_feed_quality`: images 20, description 15, specs 15, material 10, size chart 15, category 15, GTIN 10; < 70 = needs work). To-Do: `agent_failure_spike` (critical), `agent_key_expiring` / `agent_key_unused` (normal), `feed_quality` (low). GTIN: `variants.gtin` unique when set, editor validates as you type, CSV export/import (all-or-nothing) on Feed Quality. Agent traffic is counted in memory and flushed to `agent_traffic_daily` each minute.

## Localisation (i18n) — **PARKED 2026-11-28: English-only for now.** Plan below kept for later; `Intl` number/date/currency formatting (44) still applies

| # | Topic | Decision |
|---|---|---|
| 41 | Locales | Default `en-AU`. **Launch set: `ja`, `de`, `es`, `zh-Hans` (Mandarin, Simplified), `th`.** Later (APAC/Oceania focus first): `zh-Hant-HK`, `ko`, `vi`, `id`, `hi`, `fr`, `it`, `nl`, `nb`, `sv`. `pt-BR` dropped (Brazil not a key market). Registry-driven: adding a locale = one config row + strings file |
| 42 | Language ≠ currency | Independent settings, linked suggestions: picking ¥ prompts "日本語で表示しますか？", never forced. Default from `Accept-Language`, then geo; remembered in cookie `ss_lang`. Language switcher (native names: 日本語, Français…) beside currency |
| 43 | URLs / SEO | Subpath per locale: `/` = en-AU, `/ja/…`, `/fr/…` (slugs translatable per locale, fallback to English slug). `hreflang` alternates + `x-default` on every page, per-locale sitemap index, localised JSON-LD (`inLanguage`), localised OG tags, per-locale agent catalog (`/agent/catalog.json?lang=ja`) + `llms.txt` lists languages. Untranslated/unreviewed pages → English content, `noindex` + canonical to English, so no thin duplicates |
| 44 | Formatting | `Intl` everywhere: numbers, currency, dates, plurals, size units (cm default outside US). Per-locale nice-rounding already in money.rs |
| 45 | Fonts | Inter covers Latin/Vietnamese. Add self-hosted, subset, lazy-loaded Noto Sans for `ja`, `ko`, `zh-Hant`, `zh-Hans`, `th`, `hi` (Devanagari) — loaded only on that locale. Line-height/letter-spacing tuned per script (no uppercase/tight tracking on CJK/Thai/Devanagari headings) |
| 46 | Content model | Translatable fields in `*_translations` tables (product, variant option labels, collection, post, page, size chart labels, spec keys/values, SEO fields, emails, newsletter campaigns) keyed (entity_id, locale) with `status: draft | needs_review | published`, `source_hash` (detect stale when English changes), `translated_by: ai | human`. UI strings in `web/src/lib/i18n/<locale>.json`, typed keys, missing key → English |
| 47 | Translation workflow | **AI-only (no human reviewers).** Admin **Translations** page: matrix entity × locale, status, stale flags, coverage %. Pipeline: Claude drafts (brand glossary + do-not-translate list) → second AI QA pass (back-translation + glossary/number/size/price checks) → auto-publish if QA passes, else `needs_review` queue in admin for a human glance. Every item badged "AI". **Legal pages English-only** for now (non-English locales link to English legal with a notice) |
| 48 | Rollout | **Deferred — build after agentic-commerce work.** When built: infra + all 6 launch languages together; a locale appears in switcher + sitemap once UI strings + core pages pass AI QA; per-locale on/off toggle in admin |
| 49 | Agents | Agent catalog, MCP tool results and ACP checkout messages honour requested language (`lang` param / `Accept-Language`); prices still currency-driven |

| 50 | Currencies (APAC/Oceania) | Add **THB, MYR, IDR, PHP, TWD** to AUD NZD JPY SGD HKD KRW EUR USD CAD GBP. Follow Stripe per-currency rules (zero-decimal list; TWD/IDR charged in whole units even where Stripe treats them as 2-decimal; minimum charge amounts). Nice-rounding per currency (e.g. ฿1,290, RM 189, Rp 1.290.000, ₱3,490, NT$2,690). Flags for TH/MY/ID/PH/TW. Later: VND, INR, FJD. Dropped: BRL. Off: NOK/SEK/CHF. *Built 2026-11-29:* `money.rs` (rounding ฿/₱/NT$ → …90, RM → …9, Rp → …90.000; formats ฿1,290 · RM 189 · Rp 1.290.000 · ₱3,490 · NT$2,690), all five stored with 2 decimals like Stripe; `money::stripe_amount` rounds IDR/TWD to whole units and enforces Stripe's per-currency minimum (web checkout, tier 1, ACP); IDR/TWD overrides must be whole units. FX: Frankfurter + `FX_FALLBACK_URL` (open.er-api.com) for currencies ECB doesn't publish (TWD). Flags hand-drawn in `Flag.svelte` |

## Saved payments & reordering — locked 2026-11-28

| # | Topic | Decision |
|---|---|---|
| 51 | Saved methods | Stripe holds all credentials (PCI SAQ A); DB stores only Stripe `customer` + `payment_method` ids, brand, last4, expiry, type. Retail: opt-in "Save for next time" at checkout when logged in (Checkout Session `saved_payment_method_options` / `setup_future_usage=on_session`), Account → Payment Methods (list, set default, remove — remove requires fresh auth per S21). Link enabled for guests |
| 52 | Operators | Payment methods attached to the **org** (Stripe Customer per org): card + **BECS Direct Debit** (AU bank account mandate via SetupIntent). Only `org_admin` adds/removes; `buyer` can use. Invoice terms (Net 14/30) unchanged |
| 53 | Reordering | Operators: **saved order lists** (named templates of variant × qty, e.g. "Crew Uniform Pack") + **one-click reorder** from any past order or list → review screen (re-priced at current contract/sale price, stock checked, MOQ) → confirm → on-session charge to saved method (3DS handled by Stripe) or invoice. Retail: "Buy Again" on past orders → cart |
| 54 | Deferred | **Standing orders** (auto-repeat monthly/quarterly) — later, needs approval + alert rules |
| 55 | Safety | Saved methods never exposed to agents (agents use SPT, tier 2). Add/remove/use audited. Org admin notified by email when a method is added/removed. Expiring-card To-Do item for operators |

*Built (2026-11-28):* migration `0020_saved_payments.sql` (`payment_methods`, `order_lists`/`order_list_items`, `reorder_attempts`); `api/src/payment_methods.rs`, `api/src/reorder.rs`, `api/src/routes/payment_methods.rs`; web `/account/payment-methods`, operator portal Saved Lists + Payment Methods, `/account/operator/reorder` review screen, Buy Again on account orders, admin org/customer "Saved Payment Methods" card. Retail "Save for next time" is Stripe Checkout's own opt-in checkbox (`payment_method_save=enabled`). BECS bank name is derived from the BSB prefix (BSB never stored). Reorders charge AUD only; freight = org flat rate (as checkout). Operator method removal also needs S21 re-auth. Shapes in API_CONTRACT "Saved Payments & Reordering".

## Backups & data retention — locked 2026-11-28

| # | Topic | Decision |
|---|---|---|
| 56 | Nightly backups | `pg_dump -Fc` nightly (Australia/Sydney 02:00) by the api job runner (or a `backup` sidecar container), **encrypted client-side** (age/GPG public key from env `BACKUP_PUBLIC_KEY`; private key kept offline by owner) → uploaded to **(a) Lightsail bucket** `southstar-backups` and **(b) Cloudflare R2** bucket (off-AWS copy, S3-compatible, env `R2_*`). Retention: 30 daily + 12 monthly; R2 lifecycle rule deletes > 400 days. Lightsail managed-DB automatic backups (7-day PITR) remain on top |
| 57 | Backup monitoring | Each run writes `backup_runs` (started, finished, size, sha256, targets ok/failed). Failure or no success in 26h → **Critical** To-Do + email. Monthly automated **restore test**: restore latest dump into a scratch DB, row-count sanity check, record result |
| 58 | Break-glass export | Superadmin **System → Export**: step-up TOTP, builds encrypted ZIP (password chosen at download) with every table as CSV (UTF-8, formula-escaped) + the latest `pg_dump` + README describing tables. Streamed, never stored server-side; audited. Intended quarterly / before major changes |
| 59 | Retention | **Never auto-delete** orders, ledger, refunds, expenses, GST/BAS data, audit log (ATO 5-year rule; reports depend on them). **Auto-prune after roll-up** (90 days): raw `visits` → `attribution_daily`, webhook payloads (keep id/type/status), expired sessions, magic links, abandoned carts. "Close financial year" archive tool deferred (≥ 5 years out) |
| 62 | Shop categories | Tile strip at the top of Shop All (hidden while searching). Each tile = a **collection** (no second taxonomy: make a “Jackets” collection) + optional label (≤ 40) + optional image (else the collection hero), ordered, active flag, ≤ 24. Tile links `/shop?collection=<slug>` (active tile clears it). Public `GET /api/shop/categories` hides tiles whose collection has no active product. Admin **Catalogue → Shop Categories** replaces the whole list in one audited write (`shop_categories.update`). Migration `0022` |
| 63 | Gender | `products.gender` ∈ mens/womens/unisex/kids (nullable). Shop facet + `gender=` filter (OR); **unisex also matches Men and Women** and counts toward both. Not-set products drop out only when a gender is picked. Agent feed/MCP: Google `gender` male/female/unisex, `age_group` kids/adult; MCP `search_products` takes `gender`. Admin product sidebar select. Migration `0023` |
| 64 | Search | Desktop header = grey pill trigger; mobile = icon. Both open a **full-page overlay** (“Looking for something?”, close on the right, Esc): empty → Trending Searches + 8 random “You Might Like” products; typing (≥ 2 chars, 200 ms debounce) → live results + View All. Trending = `search_terms_daily` (Sydney day, normalised term) counted only for page-1 searches **with results** (junk can’t trend), top 8 over 14 days with ≥ 2 searches; topped up with product titles until real data exists; pruned after 90 days. Migration `0024` |
| 65 | Home | The full-width Journal (“Field Notes”) block is replaced by **Popular Right Now**: a product carousel (best sellers by units on paid orders, last 90 days, then featured fill; in stock; ≤ 12) with Quick Add, arrows on desktop, swipe on touch. `GET /api/shop/popular` |
| 66 | Store pause | Admin **Settings → Pause Store** (superadmin + step-up, audited): toggle, headline (≤ 80), statement (≤ 600), newsletter signup on/off. While paused every storefront route renders the holding page (logo, headline, statement, signup, legal links) as **503 + `Retry-After: 3600`** (temporary, keeps indexing); `/legal/*` stays open; email confirm/unsubscribe links (api) keep working. A signed-in admin sees the real site with a “Store Paused” bar. Server-side, checkout, operator reorder, MCP `create_checkout` and ACP complete refuse with 503 `store_paused`. Public settings carry `pause` |
| 67 | Cart suggestions | Cart drawer and `/cart` show a short **You Might Also Like** swipe row (≤ 8 compact cards, circle Quick Add) under the lines, also on an empty cart. Ranking: admin-pinned related of the cart's products → bought together (paid-order co-occurrence) → best sellers (90 days) → featured. **Never** shows a product already in the cart (server excludes; client also hides instantly after an add). Priced in the cart's currency. Adding from `/cart` doesn't open the drawer; Esc in the Quick Add sheet doesn't close the drawer. `GET /api/cart/suggestions` |
| 68 | Banners | Admin **Sales & Marketing → Banners** (both roles, audited `banners.update`, replace-all): up to 6 announcement strips stacked **above** the header (they scroll away; the header stays sticky), in list order, on every shop page (not on the pause page). Each: message (1–160, whitespace collapsed, rendered as text), optional link (same-site `/path` or `https://`), background `#RRGGBB` (swatches: Ink, Accent, Deep Water, Light Grey, or custom; text auto ink/white by luminance), **Scroll Left To Right** toggle, active toggle. Scrolling = continuous ~45 px/s loop, pauses on hover/focus, static under `prefers-reduced-motion`; the one deliberate exception to the < 300 ms motion rule (ambient, not a transition). Public via `settings/public.banners` (cached 60 s, invalidated on save). Migration `0025` |
