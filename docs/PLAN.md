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
| 6 | Operators | Commercial operator orgs: apply → admin approve. Multi-user org (`org_admin`, `buyer`). Contract price list or org-wide % discount, MOQ. Bulk size×qty grid, reorder. Pay by card or invoice (Net terms via Stripe Invoicing, admin-enabled per org). No custom/branded work, no RFQ |
| 7 | Affiliates | Apply via `/affiliates` → approve. Code + `?ref=` link (30-day cookie). Buyer discount default 10%, commission default 10% net, per-affiliate. 30-day hold → payable. Dashboard. Payout = monthly CSV + manual bank transfer |
| 8 | Newsletter | Built-in, AWS SES. Block composer in admin, preview/test/schedule, segments (all/customers/operators/affiliates), double opt-in, one-click unsubscribe (`List-Unsubscribe`), Spam Act compliant. Popup: 8s or 50% scroll, 14-day dismiss, never after signup, never on checkout/admin/agent. Welcome = 10% first-order code. Footer form too |
| 9 | Discount codes | Admin CRUD. % / fixed / free shipping, min spend, start/end, total + per-customer limits, scope (all/products/collections), first-order-only, exclude-sale-items flag. **One code per order** (welcome/affiliate/admin mutually exclusive). Operators cannot use codes. Affiliate cookie still earns commission even if another code used |
| 10 | Design | White `#FFFFFF`, ink `#0A0A0A`, greys `#F4F4F2` `#8A8A86`, accent **signal orange `#FF4F1F`** (sale, focus, cart badge, one small footer star). **Sans only**: Inter Tight (headings, tight uppercase) / Inter (body; labels/prices/specs use tabular-nums). Star used sparingly — favicon (white tile, ink star) + footer mark; never on images. Self-hosted fonts. **All animations < 300ms** (150–250ms ease-out), respect `prefers-reduced-motion` |
| 11 | Hosting | Lightsail Sydney: 2GB instance (Docker Compose: `web`, `api`, `caddy`), managed PG16, object storage bucket + CDN for images, SES. GH Actions → GHCR → ssh `compose pull && up -d`. ~US$30/mo |
| 12 | Content editor | Tiptap (JSON + sanitised HTML). Blocks: heading/text/list/quote/image (alt required)/YouTube/product card. Per-post SEO fields, scheduled publish, RSS, sitemap. Products: same editor + spec table (key/value) |
| 13 | IA | Blog = **Journal**. Header **solid white always** (hairline border). Home = **big blocky** hard-edged image grid: hero → 2-up (Fishing, Sailing) → full-width Journal → 3-up (Gear, Shop All, Commercial Accounts) → ink newsletter block. No curated picks section. Footer: newsletter, Shop/Help/Company (incl. Commercial Accounts), Instagram/YouTube/Facebook/TikTok, payment marks (Visa, Mastercard, Amex, Apple Pay, Google Pay, PayPal, Afterpay, Link), currency, ABN. Domain placeholder `southstar.com.au` |
| 14 | Attribution | First + last touch (utm_*, ref, referrer, landing) stored per session → order. Channels: TikTok, Instagram, YouTube, Facebook, AI Assistant (chatgpt.com, perplexity.ai, claude.ai, gemini, copilot), Agentic (ACP/agent route), Organic Search, Affiliate, Newsletter, Direct. Admin dashboard + CSV |
| 15 | Shipping/returns | AusPost. Standard $9.95 (free ≥ $150 AUD), Express $14.95, editable. Operator rate separate. Manual tracking entry → email. Returns 30 days: request → approve → Stripe refund, reverse commission |

| 16 | Admin visibility | `/admin` only reachable by typing URL: no links anywhere, not in sitemap/robots.txt, `X-Robots-Tag: noindex, nofollow` + `no-store`. Unauthed `/api/admin/*` → 404. Login rate-limited |
| 17 | Audit log | Append-only `audit_log` (actor, action, entity, before/after jsonb, ip, UA). Every admin mutation + logins + system/agent orders, written in same tx. `/admin/audit` (owner) with filters, diff view, CSV; per-entity History panel |
| 18 | Stubs | No domain/socials/ABN yet → `southstar.com.au`, `#`, placeholder ABN, all editable in admin settings |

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

- `admins`, `admin_sessions`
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
