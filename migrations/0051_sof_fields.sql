-- Isian yang dipakai Formulir Berlangganan (keputusan 28 Des 2026). Semua data SOF mengikuti produk dan penawaran.
-- Produk: lokasi layanan, daya bawaan colocation (A), dan produk "daya tambahan" yang tarifnya dicetak di Biaya lainnya.
ALTER TABLE products ADD COLUMN IF NOT EXISTS location text;
ALTER TABLE products ADD COLUMN IF NOT EXISTS power_amp smallint CHECK (power_amp IS NULL OR power_amp BETWEEN 1 AND 200);
ALTER TABLE products ADD COLUMN IF NOT EXISTS excess_product_id uuid REFERENCES products(id) ON DELETE SET NULL;
-- Penawaran: lama instalasi (hari kerja) dan lama pengerjaan proyek (bulan) diisi sales;
-- tanggal instalasi dan periode tagihan dipilih pelanggan saat menyetujui.
ALTER TABLE billing_documents ADD COLUMN IF NOT EXISTS install_days smallint CHECK (install_days IS NULL OR install_days BETWEEN 1 AND 365);
ALTER TABLE billing_documents ADD COLUMN IF NOT EXISTS work_months smallint CHECK (work_months IS NULL OR work_months BETWEEN 1 AND 36);
ALTER TABLE billing_documents ADD COLUMN IF NOT EXISTS install_date date;
ALTER TABLE billing_documents ADD COLUMN IF NOT EXISTS bill_period text CHECK (bill_period IS NULL OR bill_period IN ('MONTHLY', 'QUARTERLY'));
-- Bukti transfer dan pertanyaan tagihan ke finance@artawise.com (bisa diubah di Pengaturan).
UPDATE app_settings SET value = jsonb_set(value, '{email_finance}', '"finance@artawise.com"')
 WHERE key = 'company' AND COALESCE(value->>'email_finance', '') = '';
