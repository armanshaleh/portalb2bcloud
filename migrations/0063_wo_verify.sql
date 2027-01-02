-- QR verifikasi teknisi: token acak per WO dan foto wajah teknisi (staf) atau teknisi vendor.
ALTER TABLE work_orders ADD COLUMN verify_token text NOT NULL DEFAULT replace(gen_random_uuid()::text, '-', '');
CREATE UNIQUE INDEX work_orders_verify_token ON work_orders (verify_token);
ALTER TABLE work_orders ADD COLUMN vendor_photo_path text;
ALTER TABLE users ADD COLUMN photo_path text;
