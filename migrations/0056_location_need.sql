-- Kebutuhan lokasi diatur per kategori produk; kosong = mengikuti lini (Network: FIBER, Managed: OPTIONAL, Cloud: NONE).
ALTER TABLE product_categories ADD COLUMN location_need text NOT NULL DEFAULT ''
    CHECK (location_need IN ('', 'FIBER', 'BACKHAUL', 'BANDWIDTH', 'TRANSIT', 'OPTIONAL', 'NONE'));
UPDATE product_categories SET location_need = CASE
    WHEN name ~* 'backhaul' THEN 'BACKHAUL'
    WHEN name ~* 'bandwidth' THEN 'BANDWIDTH'
    WHEN name ~* 'transit' OR sk_template = 'TRANSIT' THEN 'TRANSIT'
    ELSE '' END
-- Kategori contoh (DEMO) berisi layanan campuran, jadi tetap mengikuti lini.
WHERE service_line = 'NETWORK' AND name NOT LIKE 'DEMO %';

-- Permintaan layanan memilih kategori; jenis layanan dan isian lokasi mengikutinya.
ALTER TABLE service_inquiries ADD COLUMN category_id uuid REFERENCES product_categories(id) ON DELETE SET NULL;

-- Pesanan dari katalog membawa isian yang sama dengan permintaan layanan.
ALTER TABLE pre_orders
    ADD COLUMN location text NOT NULL DEFAULT '',
    ADD COLUMN coords text NOT NULL DEFAULT '',
    ADD COLUMN net_type text NOT NULL DEFAULT '',
    ADD COLUMN point_a text NOT NULL DEFAULT '',
    ADD COLUMN point_b text NOT NULL DEFAULT '',
    ADD COLUMN target text NOT NULL DEFAULT '',
    ADD COLUMN attachment_path text,
    ADD COLUMN attachment_mime text,
    ADD COLUMN attachment_name text;
