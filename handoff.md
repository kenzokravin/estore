# Handoff — Southstar

_Last updated 2026-11-28. Last pushed commit: `6ea12aa` (admin platform)._

## What this is

Self-hosted e-commerce for **Southstar** (AU coastal/marine apparel, later dry bags). SvelteKit (`web/`) + Rust/Axum (`api/`) + Postgres 16, Stripe, AWS Lightsail. Priorities: design, SEO, **agentic purchases** (main mission).

Read in this order: `CLAUDE.md` → `docs/PLAN.md` (decisions 1–59) → `docs/API_CONTRACT.md` → `docs/FINANCE.md` → `docs/SECURITY.md` → `deploy.md`.

## Run locally

```powershell
docker compose --profile local up -d db                 # repo root
cd api; copy .env.example .env; $env:TOTP_ENFORCE="0"; cargo run          # :8080, migrates + seeds (SEED=1)
cd api; cargo run -- create-admin you@southstar.com.au  # 2nd terminal
cd web; npm i; npm run dev                              # :5173 → /admin is typed, never linked
```

Tests: `cd api; $env:DATABASE_URL="postgres://southstar:southstar@localhost:5432/southstar_test"; cargo test` (tenant-isolation tests only run against a `*_test` DB). Web: `npm run check; npm run build`.

## Done and pushed

- **Storefront**: solid white 32px header, Poppins (600 headings), blocky home grid + quick-link buttons + tile CTAs, mobile menu (65% panel, sections, search, close), shop filters/facets in URL, product page (5-image gallery, pointer-follow zoom, size buttons, size charts cm/in, details accordion under Add To Cart, You May Also Like), currency flags, newsletter popup, footer (payment marks, T&C), SEO/JSON-LD, red required markers.
- **Commerce**: cart, one-code-per-order discounts, sales w/ loss check + confirm + SALE tab, Stripe Embedded Checkout + webhooks, refunds w/ approval + per-line restock, operators (contract pricing, bulk grid, invoices), affiliates (+ socials, fraud flags), returns.
- **Admin**: 2 roles (superadmin/admin), users + invites, sessions (30d admin / 180d customer, step-up 2FA, force sign-out), grouped icon sidebar, dashboard To-Do (auto-resolve, snooze, Clear All), Data charts, finance (P&L, BAS, unit economics, SKU, reconciliation), inventory/POs/landed cost, customers + RFM multi-select, newsletter + click/open tracking + subscriber stats, audit log, glossary ⓘ tooltips, full-width pages.
- **Security**: SECURITY.md S1–S22 implemented (S23 partly — see below); 42 API tests incl. cross-tenant.

## In progress (uncommitted at time of writing — two parallel builders)

| Work | Migrations | Status |
|---|---|---|
| **Agentic commerce** (PLAN 35–40, 50, SECURITY S23): tier 0 catalog/feed.xml/MCP read tools, tier 1 MCP `create_checkout` → Stripe link, tier 2 ACP w/ per-platform keys + HMAC + idempotency, `/admin/agents` (keys, dashboard, feed quality), GTIN, currencies THB/MYR/IDR/PHP/TWD, PDF upload hardening | `0009_*` (range 0009–0019) | building |
| **Saved payments + reordering** (PLAN 51–55): Stripe customers, saved cards/BECS (org-level for operators), Account → Payment Methods, saved order lists, one-click reorder w/ re-pricing, Buy Again | `0020_*` (range 0020+) | in verification (svelte-check / test fixes) |

When resuming: check `git status`, run the full verify (clippy `--all-targets -D warnings`, cargo test on `southstar_test`, `npm run check` + `build`), review screenshots in the scratchpad `shots14/` (agents) and `shots15/` (payments), then commit both.

## Next up (queued, specced)

1. **Backups** (PLAN 56–59): nightly encrypted `pg_dump` → Lightsail bucket + **Cloudflare R2**, `backup_runs` monitoring + Critical To-Do on failure, monthly restore test, superadmin Export (encrypted ZIP: CSVs + dump), retention pruning (analytics only; never financial/audit). Deploy steps already in `deploy.md` §8.
2. Product reviews (SEO stars) — not specced yet.
3. Localisation — **parked** (English-only; plan kept in PLAN 41–49).
4. Admin MCP — **parked** (PLAN 40).

## Open decisions / owner actions

- Real Stripe test keys (`sk_test_…`) — checkout, refunds, ACP, saved methods never exercised end-to-end against Stripe.
- AWS: SES (exit sandbox), Lightsail bucket + CDN, DB; Cloudflare R2; `age-keygen` backup key (keep private key offline).
- **Set `SESSION_SECRET` in prod** (newsletter tracking links break on restart otherwise) and `AGENT_SECRET_KEY` (agent platform secrets at rest).
- Domain, socials, ABN — placeholders, editable in admin settings.
- T&C / privacy page — placeholder, needs legal review; privacy page should mention audit-log IP retention.
- Payment marks are SVG stand-ins — swap for official brand SVGs before launch.
- Real product photography (placeholders 1–2 are only 800px wide).
- GS1 barcodes when wholesale/marketplaces are planned.

## Dev DB test data (local only)

Admins `qa5-super@southstar.test` (pw `qa5-super-password!`), `qa5-admin@southstar.test`, `smoke@southstar.local`, `live-owner@southstar.test`; affiliate `REEFJACK5`; orders #10005–10007; ended test sales. Reset: `docker compose --profile local down -v` then `up -d db` (next API start reseeds).

## Gotchas

- This Windows machine reports `prefers-reduced-motion: reduce`, so animations (incl. gallery zoom) are skipped by design. Override in DevTools → Rendering to see them.
- "ACP" in code = Agentic Commerce Protocol, not the admin panel.
- `audit_log` is append-only (DB trigger) — never add update/delete paths.
- Never link `/admin` or list it in robots/sitemap.
- Migrations are immutable once committed; parallel builders use separate number ranges.
