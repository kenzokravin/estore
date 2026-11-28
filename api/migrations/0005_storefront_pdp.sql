-- Storefront filtering + product page: shared size charts, per-product chart override,
-- admin-pinned related products, indexes for the faceted product list.

CREATE TABLE size_charts (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name       TEXT NOT NULL,
    -- {unit: 'cm'|'in', columns: [text], rows: [[text]], length_columns?: [int]}
    data       JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX size_charts_name_idx ON size_charts(lower(name));

ALTER TABLE products ADD COLUMN size_chart_id UUID REFERENCES size_charts(id) ON DELETE SET NULL;
-- Per-product chart; wins over size_chart_id when set.
ALTER TABLE products ADD COLUMN size_chart JSONB;
-- Admin-pinned "You May Also Like", in display order.
ALTER TABLE products ADD COLUMN related_product_ids UUID[] NOT NULL DEFAULT '{}';
CREATE INDEX products_size_chart_idx ON products(size_chart_id);

-- Facets / filters (GET /api/products): size + colour live in variants.options.
CREATE INDEX variants_size_idx ON variants(product_id, (coalesce(options->>'Size', options->>'Volume')));
CREATE INDEX variants_colour_idx ON variants(product_id, (options->>'Colour'));
CREATE INDEX variants_in_stock_idx ON variants(product_id) WHERE stock > 0;
CREATE INDEX products_active_created_idx ON products(created_at DESC) WHERE status = 'active';
