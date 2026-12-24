-- Keputusan 24 Des 2026: cek coverage Network, alur proyek & Partnership, masa berlaku penawaran, vendor barang/jasa.

-- Hasil cek coverage/survey (diisi sales) untuk calon pelanggan atau lokasi baru pelanggan.
CREATE TABLE coverage_checks (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    prospect_id uuid REFERENCES prospects(id),
    customer_id uuid REFERENCES customers(id),
    address     text NOT NULL,
    coords      text NOT NULL DEFAULT '',
    service     text NOT NULL CHECK (service IN ('GENERAL', 'TRANSIT', 'PARTNERSHIP')),
    capacity    text NOT NULL DEFAULT '',
    result      text NOT NULL CHECK (result IN ('COVERED', 'COVERED_EXTRA', 'NOT_COVERED')),
    extra_fee   bigint NOT NULL DEFAULT 0 CHECK (extra_fee >= 0),
    pop         text NOT NULL DEFAULT '',
    media       text NOT NULL DEFAULT '',
    lead_days   integer CHECK (lead_days BETWEEN 1 AND 365),
    note        text NOT NULL DEFAULT '',
    created_by  uuid REFERENCES users(id),
    created_at  timestamptz NOT NULL DEFAULT now(),
    CHECK (prospect_id IS NOT NULL OR customer_id IS NOT NULL)
);
CREATE INDEX coverage_checks_prospect_idx ON coverage_checks (prospect_id);
CREATE INDEX coverage_checks_customer_idx ON coverage_checks (customer_id);
ALTER TABLE billing_documents ADD COLUMN coverage_id uuid REFERENCES coverage_checks(id);

-- SPK kemitraan (Partnership): perjanjian yang menjadikan mitra agen kita.
ALTER TABLE service_docs DROP CONSTRAINT service_docs_doc_kind_check;
ALTER TABLE service_docs ADD CONSTRAINT service_docs_doc_kind_check CHECK (doc_kind IN ('FAB', 'BA', 'SPK', 'BAA', 'BAST', 'PKS', 'BAP', 'SPKM'));
CREATE UNIQUE INDEX service_docs_one_spkm ON service_docs (parent_id) WHERE doc_kind = 'SPKM' AND status <> 'CANCELLED';

-- Vendor dipisah: barang atau jasa (satu PO hanya satu jenis).
ALTER TABLE vendors ADD COLUMN vendor_type text NOT NULL DEFAULT 'SERVICE' CHECK (vendor_type IN ('GOODS', 'SERVICE'));
UPDATE vendors v SET vendor_type = 'GOODS'
 WHERE EXISTS (SELECT 1 FROM purchase_orders p JOIN po_items i ON i.po_id = p.id WHERE p.vendor_id = v.id AND i.item_kind = 'GOODS')
   AND NOT EXISTS (SELECT 1 FROM purchase_orders p JOIN po_items i ON i.po_id = p.id WHERE p.vendor_id = v.id AND i.item_kind = 'SERVICE');

-- Poin pertama S&K tersimpan: masa berlaku 14 hari.
UPDATE quote_terms SET points = ARRAY['Penawaran ini berlaku 14 (empat belas) hari sejak tanggal terbit.'] || points
 WHERE cardinality(points) > 0 AND points[1] NOT ILIKE '%berlaku 14%';
UPDATE quote_term_templates SET points = ARRAY['Penawaran ini berlaku 14 (empat belas) hari sejak tanggal terbit.'] || points
 WHERE cardinality(points) > 0 AND points[1] NOT ILIKE '%berlaku 14%';

-- KSO berganti nama menjadi Partnership.
UPDATE product_categories SET name = 'Partnership' WHERE name = 'KSO'
   AND NOT EXISTS (SELECT 1 FROM product_categories c WHERE c.name = 'Partnership' AND c.service_line = product_categories.service_line);
