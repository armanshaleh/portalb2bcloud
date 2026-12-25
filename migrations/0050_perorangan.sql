-- Perorangan (keputusan 25 Des 2026): hanya Wise Cloud (colocation) dan Wise Managed, penawaran di bawah Rp10 juta,
-- cukup KTP (Verifikasi Dasar). Wise Network khusus perusahaan.
CREATE OR REPLACE FUNCTION guard_preorder_verification_level() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE line text; created timestamptz; kind text;
BEGIN
  SELECT p.service_line::text INTO line FROM products p WHERE p.id = NEW.product_id;
  SELECT c.created_at, c.customer_type::text INTO created, kind FROM customers c WHERE c.id = NEW.customer_id;
  IF kind = 'IND' THEN
    IF line = 'NETWORK' THEN
      RAISE EXCEPTION 'Wise Network is only for business accounts' USING ERRCODE = 'P0001';
    END IF;
    IF line = 'CLOUD' AND customer_verification_level(NEW.customer_id) = 'NONE' THEN
      RAISE EXCEPTION 'Upload your KTP and wait for verification before ordering' USING ERRCODE = 'P0001';
    END IF;
  ELSIF line IN ('CLOUD', 'NETWORK') AND created >= timestamptz '2026-12-22 00:00:00+07'
     AND customer_verification_level(NEW.customer_id) <> 'ADVANCED' THEN
    RAISE EXCEPTION 'Advanced Verification is required to order Wise Cloud or Wise Network' USING ERRCODE = 'P0001';
  END IF;
  RETURN NEW;
END $$;

-- Semua jalur pembuatan penawaran (staf, pesanan, prospek) lewat penjaga yang sama.
CREATE OR REPLACE FUNCTION guard_personal_quotation() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE kind text;
BEGIN
  IF NEW.doc_type::text <> 'QUO' THEN
    RETURN NEW;
  END IF;
  SELECT COALESCE((SELECT customer_type::text FROM customers WHERE id = NEW.customer_id),
                  (SELECT customer_type::text FROM prospects WHERE id = NEW.prospect_id)) INTO kind;
  IF kind = 'IND' THEN
    IF NEW.service_line::text = 'NETWORK' THEN
      RAISE EXCEPTION 'Wise Network is only for business accounts' USING ERRCODE = 'P0001';
    END IF;
    IF NEW.total >= 10000000 THEN
      RAISE EXCEPTION 'Quotations for individuals must be below Rp 10,000,000' USING ERRCODE = 'P0001';
    END IF;
  END IF;
  RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS guard_personal_quotation ON billing_documents;
CREATE TRIGGER guard_personal_quotation BEFORE INSERT ON billing_documents FOR EACH ROW EXECUTE FUNCTION guard_personal_quotation();
