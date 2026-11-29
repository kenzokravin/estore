-- Gender filter (PLAN 63). NULL = not set (excluded only when a gender filter is applied).
-- Unisex products match the Men and Women filters too.
ALTER TABLE products ADD COLUMN gender TEXT CHECK (gender IN ('mens', 'womens', 'unisex', 'kids'));

-- Dev/demo seed products (no-op on a real catalogue; seed.rs sets the same on a fresh DB).
UPDATE products SET gender = CASE slug
    WHEN 'tidewater-polo' THEN 'mens'
    WHEN 'breakwater-boardshorts' THEN 'mens'
    WHEN 'harbour-stripe-shirt' THEN 'womens'
    ELSE 'unisex' END
WHERE gender IS NULL AND slug IN ('tidewater-polo', 'reefline-sun-shirt', 'offshore-fishing-shirt', 'breakwater-boardshorts',
                                  'harbour-stripe-shirt', 'drift-dry-bag', 'squall-spray-jacket');
