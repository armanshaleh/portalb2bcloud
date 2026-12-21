-- Wise Managed (keputusan 21 Des 2026): cara bayar barang / jasa sekali bayar dipilih saat penawaran disetujui
-- (FULL = lunas, HALF = DP 50% + pelunasan 50%, STAGED = 50-30-20, DP70 = DP 70% + 30%). Tanpa Berita Acara proyek.
ALTER TABLE billing_documents ADD COLUMN IF NOT EXISTS payment_terms text
  CHECK (payment_terms IS NULL OR payment_terms IN ('FULL', 'HALF', 'STAGED', 'DP70'));
