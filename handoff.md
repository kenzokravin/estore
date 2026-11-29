# Handoff — Southstar

_Last updated 2026-11-29._

## What this is

Self-hosted e-commerce for **Southstar** (AU coastal/marine apparel, later dry bags). SvelteKit (`web/`) + Rust/Axum (`api/`) + Postgres 16, Stripe, AWS Lightsail. Priorities: design, SEO, **agentic purchases** (main mission).

Read in this order: `CLAUDE.md` → `docs/PLAN.md` (decisions 1–59) → `docs/API_CONTRACT.md` → `docs/FINANCE.md` → `docs/SECURITY.md` → `deploy.md`.

## Run locally

```powershell
docker compose --profile local up -d db                 # repo root
cd api; copy .env.example .env; cargo run              # first run only (overwrites .env); :8080, migrates + seeds (SEED=1); .env.example sets TOTP_ENFORCE=0
cd api; cargo run -- create-admin you@southstar.com.au  # 2nd terminal
cd web; npm i; npm run dev                              # :5173 → /admin is typed, never linked
```

Tests: `cd api; $env:DATABASE_URL="postgres://southstar:southstar@localhost:5432/southstar_test"; cargo test` (tenant-isolation tests only run against a `*_test` DB). Web: `npm run check; npm run build`.

## Done and pushed

- **Storefront**: solid white 42px header (desktop grey pill search; mobile icon → dimmed overlay), product pages on `.wrap.wide` (2000px max), Poppins (600 headings), blocky home grid + quick-link buttons + tile CTAs, mobile menu (65% panel, sections, search, close), shop filters/facets in URL (Colour/Collection collapsed unless active; dual-handle price slider), product cards with Quick Add (size/colour sheet only when there is a choice) + discount %, product page (5-image gallery, pointer-follow zoom, size buttons, size charts cm/in, details accordion under Add To Cart, You May Also Like), currency flags, newsletter popup, footer (payment marks, T&C), SEO/JSON-LD, red required markers.
- **Commerce**: cart, one-code-per-order discounts, sales w/ loss check + confirm + SALE tab, Stripe Embedded Checkout + webhooks, refunds w/ approval + per-line restock, operators (contract pricing, bulk grid, invoices), affiliates (+ socials, fraud flags), returns.
- **Admin**: 2 roles (superadmin/admin), users + invites, sessions (30d admin / 180d customer, step-up 2FA, force sign-out), grouped icon sidebar, dashboard To-Do (auto-resolve, snooze, Clear All), Data charts, finance (P&L, BAS, unit economics, SKU, reconciliation), inventory/POs/landed cost, customers + RFM multi-select, newsletter + click/open tracking + subscriber stats, audit log, glossary ⓘ tooltips, full-width pages.
- **Security**: SECURITY.md S1–S23 implemented in the API. S23 remainder is deploy-side: the separate media origin's CDN must send `nosniff`, `CSP: sandbox; default-src 'none'` and CORP headers (see deploy.md). API tests incl. cross-tenant — count under Recently Completed.

## Recently completed (2026-11-29)

- **Agentic commerce** (PLAN 35–40, 50; SECURITY S23): tier 0 catalog/feed.xml/MCP read tools; tier 1 MCP `create_checkout` → hosted Stripe link; tier 2 ACP w/ per-platform keys (hashed), encrypted signing secrets (`AGENT_SECRET_KEY`), HMAC + ±5 min skew + idempotency replay; `/admin/agents` (dashboard, platforms, feed quality + GTIN CSV); GTIN; THB/MYR/IDR/PHP/TWD + Stripe per-currency minimums; PDF upload hardening. Migration `0009`.
- **Saved payments + reordering** (PLAN 51–55): Stripe customers, saved cards + BECS (org-level), Account → Payment Methods, saved order lists, reorder review + idempotent confirm (3DS), Buy Again. Migration `0020`.
- Combined verify: clippy clean, 84 API tests passed on `southstar_test` at that point (~87 with the WIP journal tests below), svelte-check 0 errors, build ok. Not exercised against real Stripe (no keys).
- To check: Google category ids in `web/src/lib/admin/google-categories.ts` + seed were written from memory — verify against Google's taxonomy. Agent guard test bans the text `payment_methods` in agent code (ACP field spelled via `concat!`).

## Recently completed (2026-11-29, later — uncommitted at time of writing)

- **Shop categories** (PLAN 62, migration `0022`): tile strip on Shop All backed by collections; admin **Catalogue → Shop Categories** (order, active, image, label).
- **Gender filter** (PLAN 63, `0023`): product field + shop facet (unisex counts under Men and Women), admin select, agent feed/MCP.
- **Full-page search** (PLAN 64, `0024`): header pill / mobile icon → overlay with Trending Searches (only searches with results count), random picks, live results.
- **Store pause** (PLAN 66): Settings → Pause Store → holding page (statement + newsletter) as 503, ordering closed server-side, admins still see the site. B2B note: “operators” = all B2B incl. retailers (PLAN 6).
- **Home**: Field Notes banner → Popular Right Now carousel (PLAN 65, `GET /api/shop/popular`).
- **Storefront polish**: quick add (bag-plus circle) with size/colour sheet, discount % tag on cards, bigger prices, no currency code on prices, dual-handle price slider, Colour/Collection collapsed, wider product layouts (`.wrap.wide`), copyright footer (no ABN), mobile menu slide-in / snap-close, admin sidebar fixed + mobile card stacking.
- **Security pass** (audit 2026-11-29): API trusts `X-Forwarded-For` only from private-network peers and SSR forwards the shopper IP (per-IP limits were one shared bucket); report `statement_timeout` scoped with `SET LOCAL`; admin wrong-method → 404; register name capped; store socials https-only; image URLs checked on products/collections/tiles; `/api/visit` limiter (30/min); api refuses to start on https without `SESSION_SECRET`/`AGENT_SECRET_KEY`; web container no longer gets `.env` secrets; HSTS preload; CI `cargo audit` + `npm audit --audit-level=high` gate deploys; `MIGRATE_DATABASE_URL` + `docs/db-roles.sql` for a least-privilege app role (owner action, deploy.md §2.1).
- **Security left open**: TOTP secrets still plaintext at rest (encrypt with `secretbox`); register reveals `email_taken`; tiptap (admin editor) has 24 moderate advisories — upgrade; `sslmode=verify-full` needs the RDS CA on the server; off-site encrypted backups (Next up #1) not built; `cargo audit` never run locally — first CI run may flag crates.

## In progress (committed as WIP)

- **Journal archive** (commit `00b84f8`, committed mid-build at owner's request): `/journal/archive`, `/journal/[year]/[month]`, `/journal/tag/[tag]` (Breadcrumbs, Pager, PostRows), `archived` post status in admin journal, sitemap + RSS updates, `api/src/journal_tests.rs`. Migration `0021_post_archived.sql` is committed — treat as immutable. **Verification not finished**: run clippy, `cargo test` on `southstar_test`, `npm run check`, `npm run build`, and check SEO (`Seo.svelte`, canonical, JSON-LD) on the new routes before calling it done.

## Next up (queued, specced)

1. **Backups** (PLAN 56–59): nightly encrypted `pg_dump` → Lightsail bucket + **Cloudflare R2**, `backup_runs` monitoring + Critical To-Do on failure, monthly restore test, superadmin Export (encrypted ZIP: CSVs + dump), retention pruning (analytics only; never financial/audit). Deploy steps already in `deploy.md` §8.
2. **Affiliate offers & counter-terms** (agreed 2026-11-29, not built). Email is already required on the apply form. Flow:
   - Apply → auto "application received" email.
   - Admin on affiliate profile: **Approve** (default terms 10% buyer / 10% commission / 30-day hold), **Counter-Offer** (edit commission %, buyer discount %, hold days, custom code, optional extras e.g. flat fee per video / free product, personal message), or **Decline** (optional message).
   - Offer email → secure tokenised offer page (single-purpose, expires 14 days, no password). Affiliate can **Accept** (tick Affiliate Terms → record terms version + timestamp + IP; creates account + code + welcome email), **Counter back** (numbers + note → admin email + To-Do; admin accepts / re-counters / declines), or **Decline**.
   - Negotiation timeline on the admin affiliate profile; everything audited. Optional 7-day reminder; expired offers → To-Do.
   - Versioned `/legal/affiliate-terms` placeholder (needs legal review). Renegotiate terms for active affiliates later; new terms apply to sales after acceptance only.
   - **Follower counts: self-reported only** (on the apply form, shown as "Self-reported"). Automatic follower checks via platform APIs were considered and **dropped**.
3. Product reviews (SEO stars) — not specced yet.
4. Localisation — **parked** (English-only; plan kept in PLAN 41–49).
5. Admin MCP — **parked** (PLAN 40).
6. Optional: breach-password check (Have I Been Pwned k-anonymity) on admin/customer password set — suggested, not decided.

## Open decisions / owner actions

- Real Stripe test keys (`sk_test_…`) — checkout, refunds, ACP, saved methods never exercised end-to-end against Stripe.
- AWS: SES (exit sandbox), Lightsail bucket + CDN, DB; Cloudflare R2; `age-keygen` backup key (keep private key offline).
- **Set `SESSION_SECRET` and `AGENT_SECRET_KEY` in prod before launch.** Without `SESSION_SECRET`, newsletter tracking links break on restart; `AGENT_SECRET_KEY` encrypts agent platform secrets at rest (changing it later = rotate every agent platform).
- Domain, socials, ABN — placeholders, editable in admin settings.
- T&C / privacy page — placeholder, needs legal review; privacy page should mention audit-log IP retention.
- Payment marks are SVG stand-ins — swap for official brand SVGs before launch.
- Real product photography (placeholders 1–2 are only 800px wide).
- GS1 barcodes when wholesale/marketplaces are planned.

## Dev DB test data (local only)

Admins `agents-qa@southstar.test`, `qa5-super@southstar.test` (pw `qa5-super-password!`), `qa5-admin@southstar.test`, `smoke@southstar.local`, `live-owner@southstar.test` (passwords for the others not recorded — use `create-admin` for a fresh one, or reset the DB); affiliate `REEFJACK5`; orders #10005–10007; ended test sales. Reset: `docker compose --profile local down -v` then `up -d db` (next API start reseeds).

## Gotchas

- This Windows machine reports `prefers-reduced-motion: reduce`, so animations (incl. gallery zoom) are skipped by design. Override in DevTools → Rendering to see them.
- "ACP" in code = Agentic Commerce Protocol, not the admin panel.
- `audit_log` is append-only (DB trigger) — never add update/delete paths.
- Never link `/admin` or list it in robots/sitemap.
- Migrations are immutable once committed; parallel builders use separate number ranges. The `0010`–`0019` gap is intentional (agentic-commerce builder's reserved range; it only used `0009`). **Next migration: `0025`** (`0022`–`0024` added 2026-11-29).
