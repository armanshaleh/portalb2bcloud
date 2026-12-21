-- Verifikasi 2 level (keputusan 21 Des 2026): Verifikasi Dasar cukup untuk Wise Managed;
-- Wise Cloud dan Wise Network butuh Verifikasi Lanjutan (customer_verification_level = 'ADVANCED').
-- Pelanggan yang terdaftar sebelum aturan ini berlaku (dibuat sebelum 22 Des 2026) tidak terkena, karena dokumennya
-- diverifikasi dengan aturan lama (tanpa akta perubahan terpisah).
CREATE OR REPLACE FUNCTION guard_preorder_verification_level() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE line text; created timestamptz;
BEGIN
  SELECT p.service_line::text INTO line FROM products p WHERE p.id = NEW.product_id;
  SELECT c.created_at INTO created FROM customers c WHERE c.id = NEW.customer_id;
  IF line IN ('CLOUD', 'NETWORK') AND created >= timestamptz '2026-12-22 00:00:00+07'
     AND customer_verification_level(NEW.customer_id) <> 'ADVANCED' THEN
    RAISE EXCEPTION 'Advanced Verification is required to order Wise Cloud or Wise Network' USING ERRCODE = 'P0001';
  END IF;
  RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS guard_preorder_level ON pre_orders;
CREATE TRIGGER guard_preorder_level BEFORE INSERT ON pre_orders FOR EACH ROW EXECUTE FUNCTION guard_preorder_verification_level();
