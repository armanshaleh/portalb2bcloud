-- How a product is charged: monthly (recurring service), per action (e.g. remote hands call-out) or one time.
CREATE TYPE charge_type AS ENUM ('MONTHLY', 'PER_ACTION', 'ONE_TIME');
ALTER TABLE products ADD COLUMN charge_type charge_type NOT NULL DEFAULT 'MONTHLY';

-- Wise Managed also runs monthly and per-action services.
INSERT INTO product_categories (service_line, name) VALUES ('MANAGED', 'Remote Hands'), ('MANAGED', 'Managed Service')
ON CONFLICT DO NOTHING;

-- Device sales and setup work are one-time by nature.
UPDATE products p SET charge_type = 'ONE_TIME' FROM product_categories pc
 WHERE pc.id = p.category_id AND pc.service_line = 'MANAGED' AND pc.name IN ('Penjualan Perangkat', 'Jasa Setup & Instalasi');
