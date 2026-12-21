-- DP 70% + 30% saat dikirim hanya untuk barang yang dikirim kurir kami ke Jabodetabek / Jawa Barat (keputusan 21 Des 2026).
-- Ditandai staf di penawaran; tanpa tanda ini pelanggan hanya bisa memilih lunas di awal.
ALTER TABLE billing_documents ADD COLUMN IF NOT EXISTS dp70_allowed boolean NOT NULL DEFAULT false;
