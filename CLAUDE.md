# CLAUDE.md — Southstar

Self-hosted e-commerce for Southstar (AU coastal/marine apparel, later dry bags). Priorities: **design, SEO, agent support**.

Read first: `docs/PLAN.md` (locked decisions — do not re-litigate), `docs/API_CONTRACT.md` (web ⇄ api shapes), `docs/FINANCE.md` (financials, inventory, customer intel, sales), `docs/SECURITY.md` (threat model S1–S20 + DB efficiency rules — follow on every change), `deploy.md`.

## Layout

```
web/        SvelteKit 2 + Svelte 5 (runes), adapter-node, TypeScript. Storefront + /admin UI.
api/        Rust (Axum, sqlx, tokio). REST at /api, agent route at /agent + /llms.txt.
api/migrations/   sqlx migrations (Postgres 16). Never edit an applied migration; add a new one.
docker-compose.yml  local + prod (web, api, caddy; postgres only in local profile)
Caddyfile   / → web, /api/* /agent* /llms.txt → api
docs/       PLAN.md, API_CONTRACT.md
```

## Commands

```sh
# local stack (Postgres in docker)
docker compose --profile local up -d db
cd api && cp .env.example .env && cargo run            # :8080, runs migrations + seed on boot (SEED=1)
cd api && cargo run -- create-admin you@x.com          # prompts password
cd web && npm i && npm run dev                          # :5173, proxies /api,/agent,/llms.txt → :8080
cd web && npm run check && npm run build
cd api && cargo clippy -- -D warnings && cargo test
```

## Rules

- **Design**: white-first. Tokens live in `web/src/app.css` (`--ink`, `--white`, `--grey-1`, `--grey-2`, `--accent #FF4F1F`). Accent only for star, sale, focus, cart badge. Font: **Poppins** only (400/500/600/700; headings uppercase, tight tracking; labels/prices/specs `tabular-nums` + uppercase tracking). No monospace. Self-hosted via `@fontsource/poppins` (latin subsets, bundled to `/_app/immutable`).
- **Motion < 300ms**. Use `--dur-fast 150ms` / `--dur 200ms` / `--dur-slow 250ms`. Never exceed 300ms (exception: announcement-bar scroll, PLAN 68). **Don't** gate animations on `prefers-reduced-motion` — owner decision 2026-11-29: the site animates the same for everyone (PLAN 10).
- **Logos**: `web/src/lib/components/Logo.svelte` and `Star.svelte` inline SVG with `fill="currentColor"`. Don't use the raw black SVG files on dark backgrounds.
- **SEO**: every route sets `<svelte:head>` via `Seo.svelte` (title, description, canonical, OG, Twitter, JSON-LD). Products → `Product`/`Offer`; posts → `BlogPosting`. SSR always on for public routes. Images need `alt`, `width`, `height`.
- **B2B**: “operator” in code (`orgs`, `/api/operator/*`, `/admin/operators`) = any B2B account — commercial operators **and retailers/stockists**, all through the same portal (PLAN 6).
- **Agent route** (`/agent`, `/llms.txt`) is hidden from humans: no nav/footer links, `X-Robots-Tag: noindex`. Agents find it via `/llms.txt` and `robots.txt`. "ACP" in code = Agentic Commerce Protocol; admin panel = `admin`.
- **Admin is hidden**: never link `/admin` anywhere or list it in robots/sitemap. Unauthed `/api/admin/*` → 404.
- **Audit log**: every admin mutation calls `audit::record` in the same transaction. `audit_log` is append-only — never add update/delete paths.
- **Money** is integer minor units + ISO currency. Never floats. AUD base, `variant_prices` override, else FX + nice-rounding (`api/src/money.rs`).
- **Discounts**: one code per order, operators can't use codes. Enforced server-side.
- **UI copy** in Title Case for buttons/nav/headings.
- Secrets only via env. Never commit `.env`.
- Brand source files at repo root (`logo_text_black.svg`, `star.svg`, `placeholder*.jpg`) are originals — keep them; working copies are in `web/static/`.
