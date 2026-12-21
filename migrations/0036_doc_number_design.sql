-- Penomoran sesuai desain kanvas (keputusan 21 Des 2026), untuk dokumen baru saja; nomor lama tidak diubah.
-- Bulan angka 2 digit (26/12), bukan Romawi (26/XII). Kode dokumen layanan: FAB→SOF, BAA→SAC, BAST→SHC, PKS→MSA; SPK→WO.
-- Contoh: QUO-ENT/ATT/26/12/0001, INV-ENT/ATT/26/12/0001, SOF-ENT/ATT/26/12/0001, WO/ATT/26/12/0001, PO/ATT/26/12/0001.

CREATE OR REPLACE FUNCTION assign_billing_number() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE ctype customer_type; y smallint; m smallint; seq integer;
BEGIN
  IF NEW.customer_id IS NOT NULL THEN
    SELECT customer_type INTO ctype FROM customers WHERE id = NEW.customer_id;
  ELSE
    SELECT customer_type INTO ctype FROM prospects WHERE id = NEW.prospect_id;
  END IF;
  y := extract(year FROM NEW.issue_date); m := extract(month FROM NEW.issue_date);
  INSERT INTO billing_doc_counters(doc_type, customer_type, doc_year, doc_month, last_seq) VALUES (NEW.doc_type, ctype, y, m, 1)
  ON CONFLICT (doc_type, customer_type, doc_year, doc_month) DO UPDATE SET last_seq = billing_doc_counters.last_seq + 1
  RETURNING last_seq INTO seq;
  NEW.doc_number := NEW.doc_type::text || '-' || ctype::text || '/ATT/' || lpad((y % 100)::text, 2, '0') || '/' || lpad(m::text, 2, '0') || '/' || lpad(seq::text, 4, '0');
  RETURN NEW;
END $$;

CREATE OR REPLACE FUNCTION assign_service_doc_number() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE ctype customer_type; y smallint; m smallint; seq integer; code text;
BEGIN
  SELECT customer_type INTO ctype FROM customers WHERE id = NEW.customer_id;
  y := extract(year FROM now()); m := extract(month FROM now());
  INSERT INTO service_doc_counters(doc_kind, customer_type, doc_year, doc_month, last_seq) VALUES (NEW.doc_kind, ctype, y, m, 1)
  ON CONFLICT (doc_kind, customer_type, doc_year, doc_month) DO UPDATE SET last_seq = service_doc_counters.last_seq + 1
  RETURNING last_seq INTO seq;
  code := CASE NEW.doc_kind WHEN 'FAB' THEN 'SOF' WHEN 'BAA' THEN 'SAC' WHEN 'BAST' THEN 'SHC' WHEN 'PKS' THEN 'MSA' ELSE NEW.doc_kind END;
  NEW.doc_number := code || '-' || ctype::text || '/ATT/' || lpad((y % 100)::text, 2, '0') || '/' || lpad(m::text, 2, '0') || '/' || lpad(seq::text, 4, '0');
  RETURN NEW;
END $$;

CREATE OR REPLACE FUNCTION assign_work_order_number() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE y smallint; m smallint; seq integer;
BEGIN
  y := extract(year FROM now()); m := extract(month FROM now());
  INSERT INTO work_order_counters(doc_year, doc_month, last_seq) VALUES (y, m, 1)
  ON CONFLICT (doc_year, doc_month) DO UPDATE SET last_seq = work_order_counters.last_seq + 1
  RETURNING last_seq INTO seq;
  NEW.wo_number := 'WO/ATT/' || lpad((y % 100)::text, 2, '0') || '/' || lpad(m::text, 2, '0') || '/' || lpad(seq::text, 4, '0');
  RETURN NEW;
END $$;

CREATE OR REPLACE FUNCTION assign_po_number() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE y smallint; m smallint; seq integer;
BEGIN
  y := extract(year FROM now()); m := extract(month FROM now());
  INSERT INTO po_counters(doc_year, doc_month, last_seq) VALUES (y, m, 1)
  ON CONFLICT (doc_year, doc_month) DO UPDATE SET last_seq = po_counters.last_seq + 1
  RETURNING last_seq INTO seq;
  NEW.po_number := 'PO/ATT/' || lpad((y % 100)::text, 2, '0') || '/' || lpad(m::text, 2, '0') || '/' || lpad(seq::text, 4, '0');
  RETURN NEW;
END $$;
