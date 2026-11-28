-- Southstar initial schema. Money = BIGINT minor units. Currency = ISO 4217 text.

CREATE EXTENSION IF NOT EXISTS pgcrypto;
CREATE EXTENSION IF NOT EXISTS pg_trgm;

-- ── settings / fx ───────────────────────────────────────────────
CREATE TABLE settings (
    key        TEXT PRIMARY KEY,
    value      JSONB NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE fx_rates (
    currency   TEXT PRIMARY KEY,           -- quote currency; base is AUD
    rate       DOUBLE PRECISION NOT NULL,  -- 1 AUD = rate * currency
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ── admins ─────────────────────────────────────────────────────
CREATE TABLE admins (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email         TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    role          TEXT NOT NULL DEFAULT 'editor' CHECK (role IN ('owner','editor','fulfilment')),
    totp_secret   TEXT,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Session tokens are stored as SHA-256 hex of the cookie value (S5).
CREATE TABLE admin_sessions (
    token_hash   TEXT PRIMARY KEY,
    admin_id     UUID NOT NULL REFERENCES admins(id) ON DELETE CASCADE,
    expires_at   TIMESTAMPTZ NOT NULL,              -- absolute (12 h)
    last_seen_at TIMESTAMPTZ NOT NULL DEFAULT now(), -- idle (30 min)
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX admin_sessions_expires_idx ON admin_sessions(expires_at);
CREATE INDEX admin_sessions_admin_idx ON admin_sessions(admin_id);

-- ── operators (B2B orgs) ───────────────────────────────────────
CREATE TABLE orgs (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name              TEXT NOT NULL,
    abn               TEXT,
    contact_email     TEXT NOT NULL,
    contact_phone     TEXT,
    status            TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','approved','rejected','suspended')),
    discount_pct      INT NOT NULL DEFAULT 0 CHECK (discount_pct BETWEEN 0 AND 100),
    invoice_terms     INT,                       -- NULL = card only; else Net days
    shipping_flat     BIGINT,                    -- AUD minor; NULL = free
    stripe_customer   TEXT,
    notes             TEXT,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ── customers ──────────────────────────────────────────────────
CREATE TABLE customers (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email         TEXT NOT NULL UNIQUE,
    password_hash TEXT,
    name          TEXT,
    org_id        UUID REFERENCES orgs(id) ON DELETE SET NULL,
    stripe_customer TEXT,
    email_verified_at TIMESTAMPTZ,              -- set by magic link; gates email-matched guest orders
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE customer_sessions (
    token_hash  TEXT PRIMARY KEY,
    customer_id UUID NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    expires_at  TIMESTAMPTZ NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE magic_links (
    token_hash  TEXT PRIMARY KEY,
    email       TEXT NOT NULL,
    expires_at  TIMESTAMPTZ NOT NULL,
    used_at     TIMESTAMPTZ
);

CREATE INDEX customer_sessions_expires_idx ON customer_sessions(expires_at);
CREATE INDEX customer_sessions_customer_idx ON customer_sessions(customer_id);
CREATE UNIQUE INDEX customers_email_lower_idx ON customers(lower(email));
CREATE INDEX customers_org_idx ON customers(org_id);

CREATE TABLE addresses (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    customer_id UUID NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    line1       TEXT NOT NULL,
    line2       TEXT,
    city        TEXT NOT NULL,
    state       TEXT NOT NULL,
    postcode    TEXT NOT NULL,
    country     TEXT NOT NULL DEFAULT 'AU',
    phone       TEXT,
    is_default  BOOLEAN NOT NULL DEFAULT false
);

CREATE TABLE org_members (
    org_id      UUID NOT NULL REFERENCES orgs(id) ON DELETE CASCADE,
    customer_id UUID NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    role        TEXT NOT NULL DEFAULT 'buyer' CHECK (role IN ('org_admin','buyer')),
    PRIMARY KEY (org_id, customer_id)
);
CREATE INDEX org_members_customer_idx ON org_members(customer_id);
CREATE INDEX addresses_customer_idx ON addresses(customer_id);

-- ── catalogue ──────────────────────────────────────────────────
CREATE TABLE products (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    slug             TEXT NOT NULL UNIQUE,
    title            TEXT NOT NULL,
    subtitle         TEXT,
    description_json JSONB,
    description_html TEXT NOT NULL DEFAULT '',
    specs            JSONB NOT NULL DEFAULT '[]',   -- [{key,value}]
    status           TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','active','archived')),
    featured         BOOLEAN NOT NULL DEFAULT false,
    badges           TEXT[] NOT NULL DEFAULT '{}',
    seo_title        TEXT,
    seo_description  TEXT,
    og_image         TEXT,
    sort             INT NOT NULL DEFAULT 0,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    search           TSVECTOR GENERATED ALWAYS AS (
        setweight(to_tsvector('english', coalesce(title, '')), 'A') ||
        setweight(to_tsvector('english', coalesce(subtitle, '')), 'B') ||
        setweight(to_tsvector('english', coalesce(description_html, '')), 'C')
    ) STORED
);
CREATE INDEX products_status_sort_idx ON products(status, sort, created_at DESC);
CREATE INDEX products_featured_idx ON products(sort) WHERE featured AND status = 'active';
CREATE INDEX products_search_idx ON products USING GIN (search);
CREATE INDEX products_title_trgm_idx ON products USING GIN (title gin_trgm_ops);

CREATE TABLE product_options (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    vals       TEXT[] NOT NULL,
    position   INT NOT NULL DEFAULT 0
);
CREATE INDEX product_options_product_idx ON product_options(product_id);

CREATE TABLE variants (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id  UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    sku         TEXT NOT NULL UNIQUE,
    options     JSONB NOT NULL DEFAULT '{}',   -- {"Size":"M","Colour":"Navy"}
    price       BIGINT NOT NULL,               -- AUD minor
    compare_at  BIGINT,
    stock       INT NOT NULL DEFAULT 0,
    weight_g    INT,
    position    INT NOT NULL DEFAULT 0
);
CREATE INDEX variants_product_idx ON variants(product_id);

CREATE TABLE variant_prices (
    variant_id UUID NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    currency   TEXT NOT NULL,
    price      BIGINT NOT NULL,
    compare_at BIGINT,
    PRIMARY KEY (variant_id, currency)
);

CREATE TABLE product_images (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    url        TEXT NOT NULL,
    alt        TEXT NOT NULL,
    width      INT NOT NULL,
    height     INT NOT NULL,
    srcset     TEXT,
    position   INT NOT NULL DEFAULT 0
);
CREATE INDEX product_images_product_idx ON product_images(product_id, position);

CREATE TABLE collections (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    slug        TEXT NOT NULL UNIQUE,
    title       TEXT NOT NULL,
    description TEXT,
    hero        JSONB,                          -- Image
    sort        INT NOT NULL DEFAULT 0,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE collection_products (
    collection_id UUID NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    product_id    UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    position      INT NOT NULL DEFAULT 0,
    PRIMARY KEY (collection_id, product_id)
);
CREATE INDEX collection_products_pos_idx ON collection_products(collection_id, position);
CREATE INDEX collection_products_product_idx ON collection_products(product_id);

CREATE TABLE org_prices (
    org_id     UUID NOT NULL REFERENCES orgs(id) ON DELETE CASCADE,
    variant_id UUID NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    price      BIGINT NOT NULL,                -- AUD minor
    moq        INT NOT NULL DEFAULT 1,
    PRIMARY KEY (org_id, variant_id)
);

-- ── content ────────────────────────────────────────────────────
CREATE TABLE posts (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    slug            TEXT NOT NULL UNIQUE,
    title           TEXT NOT NULL,
    excerpt         TEXT NOT NULL DEFAULT '',
    body_json       JSONB,
    body_html       TEXT NOT NULL DEFAULT '',
    cover           JSONB,
    tags            TEXT[] NOT NULL DEFAULT '{}',
    author          TEXT NOT NULL DEFAULT 'Southstar',
    status          TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','published')),
    published_at    TIMESTAMPTZ,
    seo_title       TEXT,
    seo_description TEXT,
    og_image        TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX posts_status_published_idx ON posts(status, published_at DESC);
CREATE INDEX posts_tags_idx ON posts USING GIN (tags);

CREATE TABLE pages (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    slug            TEXT NOT NULL UNIQUE,
    title           TEXT NOT NULL,
    body_json       JSONB,
    body_html       TEXT NOT NULL DEFAULT '',
    seo_title       TEXT,
    seo_description TEXT,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ── affiliates ─────────────────────────────────────────────────
CREATE TABLE affiliates (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    customer_id        UUID REFERENCES customers(id) ON DELETE SET NULL,
    name               TEXT NOT NULL,
    email              TEXT NOT NULL UNIQUE,
    code               TEXT NOT NULL UNIQUE,     -- uppercase
    status             TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','approved','rejected','suspended')),
    buyer_discount_pct INT NOT NULL DEFAULT 10,
    commission_pct     INT NOT NULL DEFAULT 10,
    socials            JSONB NOT NULL DEFAULT '{}',
    payout_details     JSONB,
    clicks             BIGINT NOT NULL DEFAULT 0,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ── discounts ──────────────────────────────────────────────────
CREATE TABLE discount_codes (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code               TEXT NOT NULL UNIQUE,     -- uppercase
    kind               TEXT NOT NULL CHECK (kind IN ('percent','fixed','free_shipping')),
    value              BIGINT NOT NULL DEFAULT 0, -- percent (0-100) or AUD minor
    min_spend          BIGINT,                   -- AUD minor
    starts_at          TIMESTAMPTZ,
    ends_at            TIMESTAMPTZ,
    usage_limit        INT,
    per_customer_limit INT,
    scope              TEXT NOT NULL DEFAULT 'all' CHECK (scope IN ('all','products','collections')),
    scope_ids          UUID[] NOT NULL DEFAULT '{}',
    first_order_only   BOOLEAN NOT NULL DEFAULT false,
    exclude_sale       BOOLEAN NOT NULL DEFAULT false,
    source             TEXT NOT NULL DEFAULT 'admin' CHECK (source IN ('admin','welcome','affiliate')),
    affiliate_id       UUID REFERENCES affiliates(id) ON DELETE CASCADE,
    active             BOOLEAN NOT NULL DEFAULT true,
    times_used         INT NOT NULL DEFAULT 0,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX discount_codes_affiliate_idx ON discount_codes(affiliate_id);

-- ── newsletter ─────────────────────────────────────────────────
CREATE TABLE subscribers (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email           TEXT NOT NULL UNIQUE,
    status          TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','confirmed','unsubscribed','bounced')),
    source          TEXT,
    token           TEXT NOT NULL UNIQUE,
    welcome_code    TEXT,
    confirmed_at    TIMESTAMPTZ,
    unsubscribed_at TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX subscribers_email_lower_idx ON subscribers(lower(email));
CREATE INDEX subscribers_status_idx ON subscribers(status, created_at DESC);

CREATE TABLE campaigns (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    subject      TEXT NOT NULL,
    preheader    TEXT,
    blocks       JSONB NOT NULL DEFAULT '[]',
    body_html    TEXT NOT NULL DEFAULT '',
    segment      TEXT NOT NULL DEFAULT 'all' CHECK (segment IN ('all','customers','operators','affiliates')),
    status       TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','scheduled','sending','sent')),
    scheduled_at TIMESTAMPTZ,
    sent_at      TIMESTAMPTZ,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE campaign_sends (
    campaign_id   UUID NOT NULL REFERENCES campaigns(id) ON DELETE CASCADE,
    subscriber_id UUID NOT NULL REFERENCES subscribers(id) ON DELETE CASCADE,
    sent_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    opened_at     TIMESTAMPTZ,
    clicked_at    TIMESTAMPTZ,
    PRIMARY KEY (campaign_id, subscriber_id)
);

-- ── attribution ────────────────────────────────────────────────
CREATE TABLE visits (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    landing       TEXT,
    referrer      TEXT,
    utm_source    TEXT,
    utm_medium    TEXT,
    utm_campaign  TEXT,
    utm_content   TEXT,
    utm_term      TEXT,
    ref_code      TEXT,
    channel       TEXT NOT NULL,
    source        TEXT,
    first_visit_id UUID REFERENCES visits(id),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX visits_created_idx ON visits(created_at);
CREATE INDEX visits_channel_idx ON visits(created_at, channel);

-- ── carts / orders ─────────────────────────────────────────────
CREATE TABLE carts (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    customer_id   UUID REFERENCES customers(id) ON DELETE SET NULL,
    discount_id   UUID REFERENCES discount_codes(id) ON DELETE SET NULL,
    currency      TEXT NOT NULL DEFAULT 'AUD',
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE cart_items (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    cart_id    UUID NOT NULL REFERENCES carts(id) ON DELETE CASCADE,
    variant_id UUID NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    qty        INT NOT NULL CHECK (qty > 0),
    UNIQUE (cart_id, variant_id)
);
CREATE INDEX carts_updated_idx ON carts(updated_at);

CREATE SEQUENCE order_number_seq START 10001;

CREATE TABLE orders (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    number            BIGINT NOT NULL UNIQUE DEFAULT nextval('order_number_seq'),
    customer_id       UUID REFERENCES customers(id) ON DELETE SET NULL,
    org_id            UUID REFERENCES orgs(id) ON DELETE SET NULL,
    email             TEXT NOT NULL,
    status            TEXT NOT NULL DEFAULT 'paid' CHECK (status IN ('pending','paid','invoiced','shipped','delivered','cancelled','refunded','partially_refunded')),
    currency          TEXT NOT NULL,
    subtotal          BIGINT NOT NULL,
    discount          BIGINT NOT NULL DEFAULT 0,
    shipping          BIGINT NOT NULL DEFAULT 0,
    tax               BIGINT NOT NULL DEFAULT 0,
    total             BIGINT NOT NULL,
    total_aud         BIGINT NOT NULL,          -- for reporting
    discount_code     TEXT,
    discount_id       UUID REFERENCES discount_codes(id) ON DELETE SET NULL,
    affiliate_id      UUID REFERENCES affiliates(id) ON DELETE SET NULL,
    shipping_address  JSONB,
    shipping_method   TEXT,
    carrier           TEXT,
    tracking          TEXT,
    shipped_at        TIMESTAMPTZ,
    stripe_session    TEXT UNIQUE,
    stripe_payment_intent TEXT,
    channel           TEXT NOT NULL DEFAULT 'direct',
    source            TEXT,
    first_visit_id    UUID REFERENCES visits(id) ON DELETE SET NULL,
    last_visit_id     UUID REFERENCES visits(id) ON DELETE SET NULL,
    flag              TEXT,                     -- set when something needs review (amount mismatch, usage limit race…)
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX orders_created_idx ON orders(created_at DESC, id DESC);
CREATE INDEX orders_customer_idx ON orders(customer_id, created_at DESC);
CREATE INDEX orders_org_idx ON orders(org_id, created_at DESC);
CREATE INDEX orders_email_idx ON orders(lower(email));
CREATE INDEX orders_affiliate_idx ON orders(affiliate_id);
CREATE INDEX orders_pi_idx ON orders(stripe_payment_intent);
CREATE INDEX orders_status_idx ON orders(status, created_at DESC);
CREATE INDEX orders_flag_idx ON orders(created_at DESC) WHERE flag IS NOT NULL;

CREATE TABLE order_items (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id   UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    variant_id UUID REFERENCES variants(id) ON DELETE SET NULL,
    sku        TEXT NOT NULL,
    title      TEXT NOT NULL,
    options    JSONB NOT NULL DEFAULT '{}',
    qty        INT NOT NULL,
    unit       BIGINT NOT NULL,
    line       BIGINT NOT NULL
);
CREATE INDEX order_items_order_idx ON order_items(order_id);
CREATE INDEX order_items_variant_idx ON order_items(variant_id);

CREATE TABLE returns (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id    UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    items       JSONB NOT NULL DEFAULT '[]',   -- [{order_item_id, qty}]
    reason      TEXT,
    status      TEXT NOT NULL DEFAULT 'requested' CHECK (status IN ('requested','approved','rejected','received','refunded')),
    refund_amount BIGINT,
    stripe_refund TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE discount_redemptions (
    discount_id UUID NOT NULL REFERENCES discount_codes(id) ON DELETE CASCADE,
    order_id    UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    customer_id UUID REFERENCES customers(id) ON DELETE SET NULL,
    email       TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (discount_id, order_id)
);
CREATE INDEX discount_redemptions_email_idx ON discount_redemptions(discount_id, email);
CREATE INDEX discount_redemptions_customer_idx ON discount_redemptions(discount_id, customer_id);
CREATE INDEX returns_order_idx ON returns(order_id);
CREATE INDEX returns_status_idx ON returns(status, created_at DESC);

CREATE TABLE affiliate_payouts (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    affiliate_id UUID NOT NULL REFERENCES affiliates(id) ON DELETE CASCADE,
    amount       BIGINT NOT NULL,              -- AUD minor
    reference    TEXT,
    paid_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE affiliate_commissions (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    affiliate_id UUID NOT NULL REFERENCES affiliates(id) ON DELETE CASCADE,
    order_id     UUID NOT NULL UNIQUE REFERENCES orders(id) ON DELETE CASCADE,
    amount       BIGINT NOT NULL,              -- AUD minor
    status       TEXT NOT NULL DEFAULT 'held' CHECK (status IN ('held','payable','paid','reversed')),
    payable_at   TIMESTAMPTZ NOT NULL,
    payout_id    UUID REFERENCES affiliate_payouts(id) ON DELETE SET NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX affiliate_commissions_aff_idx ON affiliate_commissions(affiliate_id, status);
CREATE INDEX affiliate_commissions_payable_idx ON affiliate_commissions(payable_at) WHERE status = 'held';

-- Stripe webhook idempotency (S4).
CREATE TABLE webhook_events (
    event_id    TEXT PRIMARY KEY,
    type        TEXT NOT NULL,
    received_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Snapshot of the priced cart at Stripe session creation; webhook turns it into an order.
CREATE TABLE checkouts (
    stripe_session TEXT PRIMARY KEY,
    cart_id        UUID REFERENCES carts(id) ON DELETE SET NULL,
    snapshot       JSONB NOT NULL,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ── agentic checkout sessions (ACP) ────────────────────────────
CREATE TABLE acp_sessions (
    id          TEXT PRIMARY KEY,
    status      TEXT NOT NULL DEFAULT 'not_ready_for_payment',
    currency    TEXT NOT NULL DEFAULT 'AUD',
    items       JSONB NOT NULL DEFAULT '[]',
    buyer       JSONB,
    address     JSONB,
    fulfillment_option TEXT,
    order_id    UUID REFERENCES orders(id) ON DELETE SET NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ── contact ────────────────────────────────────────────────────
CREATE TABLE contact_messages (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name       TEXT NOT NULL,
    email      TEXT NOT NULL,
    topic      TEXT,
    message    TEXT NOT NULL,
    handled    BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ── audit log (append-only) ────────────────────────────────────
CREATE TABLE audit_log (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    actor_type  TEXT NOT NULL CHECK (actor_type IN ('admin','customer','system','agent')),
    actor_id    UUID,
    actor_email TEXT,
    action      TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id   TEXT,
    before      JSONB,
    after       JSONB,
    ip          INET,
    user_agent  TEXT
);
CREATE INDEX audit_log_at_idx ON audit_log(at DESC);
CREATE INDEX audit_log_entity_idx ON audit_log(entity_type, entity_id, at DESC);
CREATE INDEX audit_log_action_idx ON audit_log(action, at DESC);
CREATE INDEX audit_log_actor_idx ON audit_log(actor_id);

CREATE FUNCTION audit_log_immutable() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'audit_log is append-only';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER audit_log_no_update BEFORE UPDATE OR DELETE ON audit_log
    FOR EACH ROW EXECUTE FUNCTION audit_log_immutable();
