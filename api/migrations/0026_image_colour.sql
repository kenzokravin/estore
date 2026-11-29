-- Colour-specific product photos (PLAN 71): an image can be tagged with the colour option value it shows
-- (e.g. "Navy"). Quick Add and the product gallery switch to it when that colour is picked. NULL = any colour.
ALTER TABLE product_images ADD COLUMN colour TEXT CHECK (colour IS NULL OR char_length(colour) BETWEEN 1 AND 60);
