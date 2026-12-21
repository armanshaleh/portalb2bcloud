-- Keputusan 21 Des 2026 (lihat CLAUDE.md, bagian "Keputusan 21 Des 2026").
-- 1) Verifikasi pelanggan 2 level: Dasar (KTP + NPWP) dan Lanjutan (akta pendirian, akta perubahan terakhir, SK Kemenkumham, NIB).
-- 2) Pesanan Pembelian (PO) untuk barang dan jasa: jenis item, satuan, lokasi pengiriman/instalasi, masa berlangganan.
-- Hanya menambah kolom/tipe/fungsi; tidak mengubah data atau perilaku yang sudah ada.

-- ───────────── 1. Verifikasi pelanggan ─────────────
-- Akta perubahan terakhir punya dokumen sendiri (AKTA tetap dipakai untuk akta pendirian).
ALTER TYPE legal_doc_type ADD VALUE IF NOT EXISTS 'AKTA_PERUBAHAN';

ALTER TABLE customers
  ADD COLUMN IF NOT EXISTS website                text,
  ADD COLUMN IF NOT EXISTS akta_pendirian_no      text,
  ADD COLUMN IF NOT EXISTS akta_pendirian_date    date,
  ADD COLUMN IF NOT EXISTS akta_pendirian_notary  text,
  -- true = pelanggan menyatakan "Tidak ada akta perubahan"; kolom akta perubahan dibiarkan kosong.
  ADD COLUMN IF NOT EXISTS no_akta_perubahan      boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS akta_perubahan_no      text,
  ADD COLUMN IF NOT EXISTS akta_perubahan_date    date,
  ADD COLUMN IF NOT EXISTS akta_perubahan_notary  text,
  -- kemenkumham_sk (nomor) sudah ada sejak 0001.
  ADD COLUMN IF NOT EXISTS kemenkumham_sk_date    date;

-- Level verifikasi dihitung dari dokumen KYC yang sudah VERIFIED:
--   'NONE'     → belum lengkap
--   'BASIC'    → Verifikasi Dasar: KTP penanggung jawab + NPWP (cukup untuk Wise Managed)
--   'ADVANCED' → Verifikasi Lanjutan: + akta pendirian, akta perubahan (atau no_akta_perubahan), SK Kemenkumham, NIB
--                (wajib untuk Wise Cloud dan Wise Network)
-- Pelanggan individu (IND) cukup KTP untuk BASIC dan tidak punya level ADVANCED.
CREATE OR REPLACE FUNCTION customer_verification_level(p_customer uuid) RETURNS text
LANGUAGE sql STABLE AS $$
  WITH c AS (SELECT id, customer_type, no_akta_perubahan FROM customers WHERE id = p_customer),
       d AS (SELECT DISTINCT doc_type::text AS t FROM legal_documents
             WHERE customer_id = p_customer AND status = 'VERIFIED')
  SELECT CASE
    WHEN c.customer_type = 'IND' THEN
      CASE WHEN EXISTS (SELECT 1 FROM d WHERE t = 'KTP') THEN 'BASIC' ELSE 'NONE' END
    WHEN NOT (EXISTS (SELECT 1 FROM d WHERE t IN ('KTP_DIRECTOR', 'KTP'))
              AND EXISTS (SELECT 1 FROM d WHERE t = 'NPWP')) THEN 'NONE'
    WHEN EXISTS (SELECT 1 FROM d WHERE t = 'AKTA')
         AND (c.no_akta_perubahan OR EXISTS (SELECT 1 FROM d WHERE t = 'AKTA_PERUBAHAN'))
         AND EXISTS (SELECT 1 FROM d WHERE t = 'SK_KEMENKUMHAM')
         AND EXISTS (SELECT 1 FROM d WHERE t = 'NIB') THEN 'ADVANCED'
    ELSE 'BASIC'
  END
  FROM c
$$;

-- ───────────── 2. Pesanan Pembelian: barang dan jasa ─────────────
ALTER TABLE purchase_orders
  -- delivery_date (sejak 0018) = "Tanggal Diperlukan": tanggal barang tiba atau layanan aktif.
  ADD COLUMN IF NOT EXISTS delivery_location    text,
  -- Masa berlangganan minimal (bulan) untuk item jasa berlangganan; NULL bila PO tanpa jasa berlangganan.
  ADD COLUMN IF NOT EXISTS subscription_months  smallint CHECK (subscription_months IS NULL OR subscription_months > 0);

ALTER TABLE po_items
  -- GOODS = barang · SERVICE_ONCE = jasa sekali bayar · SERVICE_MONTHLY = jasa berlangganan (bulanan).
  ADD COLUMN IF NOT EXISTS item_kind text NOT NULL DEFAULT 'GOODS'
    CHECK (item_kind IN ('GOODS', 'SERVICE_ONCE', 'SERVICE_MONTHLY')),
  -- Satuan jumlah: pcs (barang), Mbps/Gbps (local loop, IP transit), U (colocation), atau satuan lain.
  ADD COLUMN IF NOT EXISTS unit text NOT NULL DEFAULT 'pcs';

-- Data lama: item OPEX bulanan dianggap jasa berlangganan, OPEX lain jasa sekali bayar; CAPEX/HPP tetap barang.
UPDATE po_items SET item_kind = 'SERVICE_MONTHLY' WHERE monthly AND item_kind = 'GOODS';
UPDATE po_items SET item_kind = 'SERVICE_ONCE' WHERE cost_class = 'OPEX' AND NOT monthly AND item_kind = 'GOODS';
