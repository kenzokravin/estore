# Security & DB Efficiency

Threat model for a self-hosted store taking payments. Stripe holds card data (we never see PANs → PCI SAQ A). What we protect: admin access, customer PII, money flows (prices, discounts, refunds, commissions), availability.

## Attack vectors → mitigations

| # | Vector | Mitigation |
|---|---|---|
| S1 | **Price / cart tampering** (client sends price, qty −1, currency trick) | Server recomputes every price from DB at cart + checkout + webhook. Client sends only `variant_id` + `qty` (1–99 int). Stripe line items built server-side. Webhook verifies `amount_total` == stored order total, else flag + hold |
| S2 | **Discount abuse** (code stacking, brute-forcing codes, per-customer limit bypass via new emails, race on usage limit) | One-code rule server-side. Code lookup rate-limited (10/min/IP+cart). Usage limit enforced with `UPDATE discount_codes SET used = used + 1 WHERE id=$1 AND (max_uses IS NULL OR used < max_uses) RETURNING` at webhook (atomic). Per-customer limit keyed on normalised email (lowercase, strip `+tag`, Gmail dots) |
| S3 | **Affiliate fraud** (self-referral, cookie stuffing) | No commission if buyer email/customer == affiliate's. Commission held 30 days, reversed on refund. Fraud report `GET /api/admin/affiliates/flags` (owner, admin Affiliates → Flags): refund rate > 30 % on ≥ 5 orders, referred orders from the affiliate's own network (/24 · /48; affiliate IPs = application IP + their customer sign-ins; buyer IP stored on `orders.ip`) or own non-webmail email domain, blocked self-referral count |
| S4 | **Webhook forgery / replay** | Stripe signature HMAC-SHA256 verify with constant-time compare, 5-min timestamp tolerance, `webhook_events.event_id UNIQUE` idempotency. SES feedback `POST /api/ses/events`: SNS signature verified (SignatureVersion 1 SHA1withRSA / 2 SHA256withRSA) against a cert fetched only from `https://sns.<region>.amazonaws.com/*.pem` (same region as the topic, cached 24 h), optional topic pin `SES_SNS_TOPIC_ARN`, 1 h timestamp window, `SubscribeURL` confirmed only on the same host allowlist; idempotent via `webhook_events` (`provider=ses`) |
| S5 | **Auth attacks** (credential stuffing, brute force, session theft, enumeration) | argon2id (m=19MiB,t=2,p=1). Login rate limit per IP + per account, exponential backoff, lockout notice email (sent once per account per hour, in the background so the 429 is identical whether or not the account exists). Identical error + timing for unknown user. TOTP for admin (mandatory for every admin, PLAN 19a); codes are single-use — `admins.totp_last_step` is claimed with `UPDATE … WHERE totp_last_step < $step`, so a code (or an older one in the ±1 skew window) can't be replayed. Re-enrolling an account that has TOTP needs a valid unused `current_code`; the new secret stays in `totp_pending` until verified; setup/verify/failures are audited. Session tokens: 256-bit random, store **SHA-256 hash** in DB, httpOnly+Secure+SameSite=Lax, rotate on login/privilege change, admin idle timeout 30 min / absolute 12 h. Magic links single-use, 15 min, hashed |
| S6 | **CSRF** | SameSite=Lax cookies + check `Origin`/`Sec-Fetch-Site` on all non-GET in api middleware. SvelteKit `csrf.checkOrigin` on |
| S7 | **XSS** (rich text, product descriptions, reviews later, admin-injected) | Tiptap HTML sanitised server-side with `ammonia` allowlist on save. Svelte `{@html}` only for sanitised fields. Strict CSP via SvelteKit `kit.csp` (nonce, `script-src 'self' js.stripe.com`, `frame-src js.stripe.com`, `img-src self MEDIA_BASE_URL data:`) |
| S8 | **SQL injection** | sqlx bound params only. No string-built SQL; sort/filter columns via enum → static SQL fragment |
| S9 | **IDOR / broken access** (view other orders, operator sees other org prices, editor reaches finance) | Every query scoped: `WHERE customer_id = $session` / `org_id = $session_org`. Role checks per handler (`require_super` / `require_admin`, PLAN 19a). Order lookups by unguessable UUID or number+email. Tests for cross-tenant access |
| S10 | **Mass assignment** | Explicit DTO structs per endpoint (`#[serde(deny_unknown_fields)]` on admin inputs). Never deserialize into DB models |
| S11 | **File upload** (malware, SVG XSS, huge files, path traversal) | Max 10 MB, allowlist JPEG/PNG/WebP/AVIF by magic bytes (not extension), re-encode via `image` crate (strips EXIF/GPS + payloads), **no SVG uploads**, random UUID keys, served from bucket domain (separate origin) |
| S12 | **SSRF** (FX URL, image URLs, webhooks) | Outbound only to fixed hosts from config. No user-supplied fetch URLs |
| S13 | **Bots / scraping / carding** (card testing via checkout) | Stripe Radar on. Rate limit checkout create (5/min/IP). Cloudflare-free: Caddy + tower `governor` rate limiting. Honeypot field + timing check on forms (subscribe/contact/apply). Agent route: rate limit per IP + optional API key for ACP |
| S14 | **Agent route abuse** (prompt-injection payloads in product data reaching agents, ACP order spam) | Agent responses are pure data (no instructions). ACP checkout requires Stripe Shared Payment Token; same server-side pricing as S1. Rate limit. Orders tagged `agentic` for review |
| S15 | **Admin discovery** | Hidden route (decision 16). Unauthed `/api/admin/*` → 404. Optional IP allowlist via Caddy env `ADMIN_ALLOW_IPS` |
| S16 | **Refund / financial insider abuse** | Refund approval workflow (decision in FINANCE). Audit log append-only (DB trigger rejects UPDATE/DELETE; app DB role has no TRUNCATE). Superadmin-only role changes; last active superadmin can't be demoted/deactivated (409) |
| S17 | **Email abuse** (newsletter subscribe bombing, header injection) | Double opt-in, rate limit, strip CR/LF in all header values, signed unsubscribe tokens |
| S18 | **Secrets / infra** | Env-only secrets, `.env` 600. SSH key-only, port 22 limited to your IP. DB not public. Containers run non-root, read-only rootfs where possible. `cargo audit` + `npm audit` in CI. Dependabot |
| S19 | **DoS / resource exhaustion** | Body size limit (1 MB JSON, 10 MB upload), request timeout 15 s, pagination max 100, DB pool max 20 with acquire timeout, statement_timeout 5 s for public queries |
| S20 | **Privacy (AU Privacy Act / APPs)** | Minimal PII. Nightly job truncates IPs older than 30 days to /24 (IPv4) · /48 (IPv6) in every table that stores one: `login_events.ip`, `orders.ip`, `affiliates.apply_ip` (`jobs::IP_TABLES`). `visits` and `contact_messages` never store IPs; `customer_sessions`/`admin_sessions` and `campaign_clicks` keep only the /24 · /48 network (`ip_net`, for the S22 session list). **`audit_log.ip` is not truncated**: the audit log is append-only by design (DB trigger rejects UPDATE/DELETE, S16) and keeps full IPs as security evidence (mention this in the privacy page). Customer data export + delete on request, privacy page |

Headers (Caddy + SvelteKit): HSTS preload, `X-Content-Type-Options`, `Referrer-Policy`, `Permissions-Policy` (camera/mic/geo off), `frame-ancestors 'none'`, CSP above.

## DB efficiency

Rules:
1. **No N+1.** Lists load children in one query (`WHERE product_id = ANY($1)`) or `json_agg` lateral joins. Product list = 1–2 queries regardless of page size.
2. **Indexes** for every FK and every filter/sort used:
   - `products(status, published_at DESC)`, `products(slug) UNIQUE`, partial `WHERE featured`
   - `variants(product_id)`, `variants(sku) UNIQUE`, `variant_prices(variant_id, currency) UNIQUE`
   - `collection_products(collection_id, position)`
   - `posts(status, published_at DESC)`, `posts(slug) UNIQUE`
   - `orders(customer_id, created_at DESC)`, `orders(org_id, created_at DESC)`, `orders(created_at)`, `orders(stripe_session_id) UNIQUE`
   - `order_items(order_id)`, `order_items(variant_id)`
   - `stock_movements(variant_id, at DESC)`, `ledger_entries(account, at)`, `ledger_entries(source_type, source_id)`
   - `visits(session_id)`, `visits(created_at)`, `audit_log(at DESC)`, `audit_log(entity_type, entity_id, at DESC)`
   - `discount_codes(lower(code)) UNIQUE`, `subscribers(lower(email)) UNIQUE`, `customers(lower(email)) UNIQUE`
   - sessions: `(token_hash) UNIQUE`, `(expires_at)` for cleanup
   - search: `products` generated `tsvector` column + GIN index (title, subtitle, specs); `pg_trgm` GIN on title for typo tolerance
3. **Keyset pagination** for large/append-only tables (audit, movements, ledger, orders admin): `WHERE (at, id) < ($cursor) ORDER BY at DESC, id DESC LIMIT n`. Offset OK only for small catalogue lists.
4. **Money aggregates** via SQL `SUM ... GROUP BY` with date range filters, never in Rust loops. Reports over ledger use the `(account, at)` index. Add **daily rollup table** `finance_daily(date, account, amount)` refreshed by job if P&L queries exceed ~200 ms.
5. **Analytics**: `visits` is the biggest table — monthly partitioning (`PARTITION BY RANGE (created_at)`) once > 5M rows; channel dashboard reads `attribution_daily` rollup.
6. **Caching**: public catalogue/posts/settings responses cached in-process (`moka`, 60 s TTL, invalidated on admin write) + `Cache-Control: public, s-maxage=60, stale-while-revalidate=300` for SSR pages without session. FX rates cached in memory. Active-sale lookup cached (invalidated on go-live/end).
7. **Pool**: sqlx `PgPool` max 20 (micro DB = ~100 conns limit), `acquire_timeout 3s`, `statement_timeout` 5 s public / 30 s reports.
8. **Transactions** short; stock decrement + order insert + ledger + audit in one tx with `SELECT ... FOR UPDATE` on affected variants ordered by id (no deadlocks).
9. **Observability**: `pg_stat_statements` enabled; log queries > 200 ms (`log_min_duration_statement`). `EXPLAIN ANALYZE` any new report query before merge.
10. Cleanup job nightly: expired sessions, magic links, abandoned carts > 30 d, IP truncation (S20). Every minute: ACP sessions stuck `in_progress` > 10 min with no order go back to `ready_for_payment` (audited `acp.session_released`); any PaymentIntent Stripe already holds for the session is recorded on it first and reused by the retried completion, so it can't double charge.

## Session & upload policy (locked 2026-11-28)

| # | Topic | Decision |
|---|---|---|
| S21 | Session lifetimes | **Admin: 30 days** rolling (user choice — low-target stage), configurable by superadmin in Settings (`admin_session_days`, `admin_idle_minutes` optional). **Step-up**: refunds > threshold, payouts, role/user changes, settings, agent keys require a fresh TOTP if last 2FA > 12h. **Customer: 180 days** rolling, token rotated on renewal; re-auth (password or magic link) for email/password/address changes and returns if last auth > 15 min. Password change / 2FA reset / deactivate → revoke all that account's sessions |
| S22 | Force sign-out | Superadmin **Sessions** panel: Sign Out All Customers, Sign Out All Admins (except me), per-user sign-out (admin + customer profiles), active session list (device/UA, IP /24, last seen) per user. Implemented as session delete + per-account `session_epoch` bump (cookie carries epoch → instant invalidation; *built:* the epoch is stored on the session row and checked in the same lookup — equivalent, no cookie format change). Typed confirmation, audited |
| S23 | Upload hardening | Existing: magic-byte allowlist (JPEG/PNG/WebP), no SVG, re-encode strips payload + EXIF, random keys, 10 MB, separate media origin. Add: **PDF receipts** — reject PDFs with `/JavaScript`, `/JS`, `/OpenAction`, `/Launch`, `/EmbeddedFile`, `/AA`, `/RichMedia`, `/XFA`; serve with `Content-Disposition: attachment`; media origin sends `X-Content-Type-Options: nosniff` + `Content-Security-Policy: sandbox; default-src 'none'` + `Cross-Origin-Resource-Policy`. Only admins upload today; any future public upload (e.g. return photos) uses the same pipeline + per-IP quota + quarantine until processed. Original filenames never used in paths or headers |
