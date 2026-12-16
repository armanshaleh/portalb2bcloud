-- Product categories managed in the portal, each belonging to one service line.
CREATE TABLE product_categories (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    service_line service_line NOT NULL,
    name         text NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX product_categories_line_name ON product_categories (service_line, lower(name));

INSERT INTO product_categories (service_line, name) VALUES
  ('CLOUD', 'Colocation'), ('CLOUD', 'Dedicated Server'),
  ('NETWORK', 'Internet Fiber Optic'), ('NETWORK', 'Bandwidth Internet'), ('NETWORK', 'IP Transit'), ('NETWORK', 'Content'),
  ('MANAGED', 'Penjualan Perangkat'), ('MANAGED', 'Jasa Setup & Instalasi');

ALTER TABLE products ADD COLUMN category_id uuid REFERENCES product_categories(id) ON DELETE RESTRICT;

-- Existing products: map the old fixed category, falling back to the first category of the product's line.
UPDATE products p SET category_id = pc.id FROM product_categories pc
 WHERE pc.service_line = p.service_line AND pc.name = CASE
       WHEN p.category = 'COLOCATION' THEN 'Colocation'
       WHEN p.category = 'CLOUD_SERVER' THEN 'Dedicated Server'
       WHEN p.category = 'DEDICATED_INTERNET' THEN 'Internet Fiber Optic'
       WHEN p.service_line = 'MANAGED' THEN 'Jasa Setup & Instalasi' END;
UPDATE products p SET category_id = (SELECT id FROM product_categories pc WHERE pc.service_line = p.service_line ORDER BY created_at, name LIMIT 1)
 WHERE category_id IS NULL;
ALTER TABLE products ALTER COLUMN category_id SET NOT NULL;
