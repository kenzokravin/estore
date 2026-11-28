-- Agentic commerce (PLAN 35–39): GTIN per variant, Google product category per collection, tier-1
-- checkout links, tier-2 agent platforms (hashed keys + encrypted signing secrets, rotation overlap),
-- ACP idempotency store, agent failure log (To-Do spike detection) and daily agent traffic counters.

-- ── catalogue ──────────────────────────────────────────────────
-- Google product taxonomy id (e.g. 212 = Apparel & Accessories > Clothing > Shirts & Tops).
ALTER TABLE collections ADD COLUMN google_category INT CHECK (google_category IS NULL OR google_category > 0);

-- GTIN-8/12/13/14 (check digit validated in the api); empty = feeds send identifier_exists=no.
ALTER TABLE variants ADD COLUMN gtin TEXT CHECK (gtin IS NULL OR gtin ~ '^([0-9]{8}|[0-9]{12,14})$');
CREATE UNIQUE INDEX variants_gtin_idx ON variants(gtin) WHERE gtin IS NOT NULL;

-- Sensible defaults for the demo collections (admins edit per collection).
UPDATE collections SET google_category = CASE slug
    WHEN 'shirts' THEN 212             -- Clothing > Shirts & Tops
    WHEN 'outerwear' THEN 5598         -- Clothing > Outerwear > Coats & Jackets
    WHEN 'offshore' THEN 5322          -- Clothing > Activewear
    WHEN 'equipment' THEN 5181         -- Luggage & Bags
    WHEN 'gear' THEN 1011              -- Sporting Goods > Outdoor Recreation
    WHEN 'coastal-essentials' THEN 1604 -- Apparel & Accessories > Clothing
    WHEN 'sailing' THEN 1604
    WHEN 'fishing' THEN 1604
END
WHERE google_category IS NULL;

-- ── tier 2: agent platforms ────────────────────────────────────
CREATE TABLE agent_platforms (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name               TEXT NOT NULL,
    status             TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'revoked')),
    rate_limit_per_min INT NOT NULL DEFAULT 120 CHECK (rate_limit_per_min BETWEEN 1 AND 10000),
    expires_at         TIMESTAMPTZ,                 -- whole platform credential expiry (optional)
    created_by         UUID REFERENCES admins(id) ON DELETE SET NULL,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    rotated_at         TIMESTAMPTZ,
    revoked_at         TIMESTAMPTZ,
    last_used_at       TIMESTAMPTZ
);
CREATE UNIQUE INDEX agent_platforms_name_idx ON agent_platforms(lower(name)) WHERE status = 'active';
CREATE INDEX agent_platforms_created_idx ON agent_platforms(created_at DESC);

-- One row per issued key + signing secret pair. Current pair: retires_at IS NULL. Rotation sets the
-- previous pair's retires_at = now() + overlap, so both work until then.
CREATE TABLE agent_platform_keys (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    platform_id UUID NOT NULL REFERENCES agent_platforms(id) ON DELETE CASCADE,
    key_hash    TEXT NOT NULL UNIQUE,              -- SHA-256 hex of the bearer key
    key_prefix  TEXT NOT NULL,                     -- first 12 chars, for display
    secret_enc  BYTEA NOT NULL,                    -- AES-256-GCM(nonce ‖ ciphertext ‖ tag), key AGENT_SECRET_KEY
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    retires_at  TIMESTAMPTZ
);
CREATE INDEX agent_platform_keys_platform_idx ON agent_platform_keys(platform_id, created_at DESC);

-- Idempotency-Key store (24 h): identical replays get the stored response.
CREATE TABLE agent_idempotency (
    platform_id UUID NOT NULL REFERENCES agent_platforms(id) ON DELETE CASCADE,
    key         TEXT NOT NULL,
    method      TEXT NOT NULL,
    path        TEXT NOT NULL,
    body_hash   TEXT NOT NULL,
    status      SMALLINT,                          -- NULL while the first request is in flight
    response    BYTEA,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (platform_id, key)
);
CREATE INDEX agent_idempotency_created_idx ON agent_idempotency(created_at);

ALTER TABLE acp_sessions ADD COLUMN platform_id UUID REFERENCES agent_platforms(id) ON DELETE SET NULL;
ALTER TABLE acp_sessions ADD COLUMN agent_name TEXT;
CREATE INDEX acp_sessions_platform_idx ON acp_sessions(platform_id, created_at DESC);
CREATE INDEX acp_sessions_created_idx ON acp_sessions(created_at DESC);

-- ── orders ─────────────────────────────────────────────────────
ALTER TABLE orders ADD COLUMN agent_tier SMALLINT CHECK (agent_tier IS NULL OR agent_tier IN (1, 2));
ALTER TABLE orders ADD COLUMN agent_platform_id UUID REFERENCES agent_platforms(id) ON DELETE SET NULL;
ALTER TABLE orders ADD COLUMN agent_name TEXT;
CREATE INDEX orders_agent_idx ON orders(created_at, agent_tier) WHERE agent_tier IS NOT NULL;
CREATE INDEX orders_agent_platform_idx ON orders(agent_platform_id) WHERE agent_platform_id IS NOT NULL;

-- ── tier 1: hosted Stripe Checkout links created by agents ─────
CREATE TABLE agent_checkouts (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    stripe_session TEXT UNIQUE,                    -- NULL when link creation failed
    agent_name     TEXT NOT NULL,
    mcp_session    TEXT,
    ip_net         CIDR,                           -- /24 · /48 only (S20)
    currency       TEXT NOT NULL,
    total          BIGINT NOT NULL,
    total_aud      BIGINT NOT NULL,
    items          JSONB NOT NULL,                 -- [{variant_id, sku, qty, unit}]
    status         TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'failed')),
    error          TEXT,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at     TIMESTAMPTZ
);
CREATE INDEX agent_checkouts_created_idx ON agent_checkouts(created_at DESC);

-- Failed agent checkout attempts (both tiers) — dashboard list + To-Do spike detection. Pruned at 90 d.
CREATE TABLE agent_failures (
    id          BIGSERIAL PRIMARY KEY,
    at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    tier        SMALLINT NOT NULL CHECK (tier IN (1, 2)),
    platform_id UUID REFERENCES agent_platforms(id) ON DELETE SET NULL,
    agent_name  TEXT,
    code        TEXT NOT NULL,
    ref         TEXT                               -- acp session id / agent_checkouts id
);
CREATE INDEX agent_failures_at_idx ON agent_failures(at DESC);

-- Agent traffic by agent name (flushed from memory every minute; no per-request writes).
CREATE TABLE agent_traffic_daily (
    day        DATE NOT NULL,
    agent_name TEXT NOT NULL,
    endpoint   TEXT NOT NULL,
    hits       BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (day, agent_name, endpoint)
);

-- ── feed quality (admin Agents → Feed Quality + To-Do) ─────────
-- One definition of "agent-ready" per product, scored 0–100. Missing GTIN only costs 10 points: it's
-- a nudge (PLAN 39), not an error.
CREATE VIEW agent_feed_quality AS
SELECT q.*,
       (LEAST(q.images, 3) * 20 / 3)
     + CASE WHEN q.description_len >= 150 THEN 15 WHEN q.description_len >= 50 THEN 8 ELSE 0 END
     + CASE WHEN q.specs >= 3 THEN 15 WHEN q.specs >= 1 THEN 8 ELSE 0 END
     + CASE WHEN q.has_material THEN 10 ELSE 0 END
     + CASE WHEN q.has_size_chart OR NOT q.needs_size_chart THEN 15 ELSE 0 END
     + CASE WHEN q.google_category IS NOT NULL THEN 15 ELSE 0 END
     + CASE WHEN q.variants = 0 THEN 0 ELSE 10 * (q.variants - q.missing_gtin) / q.variants END AS score
FROM (
    SELECT p.id AS product_id, p.slug, p.title, p.status, p.sort,
           img.n AS images,
           length(btrim(regexp_replace(p.description_html, '<[^>]*>', ' ', 'g'))) AS description_len,
           jsonb_array_length(CASE WHEN jsonb_typeof(p.specs) = 'array' THEN p.specs ELSE '[]'::jsonb END) AS specs,
           EXISTS (SELECT 1 FROM jsonb_array_elements(CASE WHEN jsonb_typeof(p.specs) = 'array' THEN p.specs ELSE '[]'::jsonb END) s
                   WHERE lower(s->>'key') IN ('material', 'fabric')) AS has_material,
           (p.size_chart IS NOT NULL OR p.size_chart_id IS NOT NULL) AS has_size_chart,
           EXISTS (SELECT 1 FROM product_options o WHERE o.product_id = p.id AND lower(o.name) = 'size') AS needs_size_chart,
           v.n AS variants,
           v.missing_gtin,
           cat.google_category
    FROM products p
    LEFT JOIN LATERAL (SELECT count(*)::int AS n FROM product_images i WHERE i.product_id = p.id) img ON true
    LEFT JOIN LATERAL (SELECT count(*)::int AS n, (count(*) FILTER (WHERE gtin IS NULL))::int AS missing_gtin
                       FROM variants WHERE product_id = p.id) v ON true
    LEFT JOIN LATERAL (SELECT c.google_category FROM collection_products cp JOIN collections c ON c.id = cp.collection_id
                       WHERE cp.product_id = p.id AND c.google_category IS NOT NULL
                       ORDER BY (c.google_category IN (166, 1604, 988, 1011, 5322)), c.sort LIMIT 1) cat ON true
    WHERE p.status <> 'archived'
) q;
