-- Shop All category strip (PLAN 62): curated, ordered tiles at the top of /shop, each pointing at a
-- collection (the tile filters Shop All to it). Image falls back to the collection hero; label to its title.
CREATE TABLE shop_categories (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    collection_id UUID NOT NULL UNIQUE REFERENCES collections(id) ON DELETE CASCADE,
    label         TEXT CHECK (label IS NULL OR char_length(label) BETWEEN 1 AND 40),
    image         JSONB,                       -- Image; NULL = collection hero
    position      INT NOT NULL DEFAULT 0,
    active        BOOLEAN NOT NULL DEFAULT true,
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX shop_categories_active_position ON shop_categories (position) WHERE active;

-- Dev/demo: start with the product-type collections that already exist (no-op on an empty catalogue).
INSERT INTO shop_categories (collection_id, position)
SELECT id, row_number() OVER (ORDER BY array_position(ARRAY['shirts','outerwear','gear','equipment'], slug))
FROM collections WHERE slug IN ('shirts', 'outerwear', 'gear', 'equipment');
