-- Titik koordinat lokasi di permintaan layanan (wajib untuk Wise Network, dipakai cek coverage).
ALTER TABLE service_inquiries ADD COLUMN coords text NOT NULL DEFAULT '';
-- Jenis layanan Network pada permintaan: FIBER (ke lokasi), BACKHAUL, BANDWIDTH / TRANSIT (di titik interkoneksi).
ALTER TABLE service_inquiries ADD COLUMN net_type text NOT NULL DEFAULT '';
-- Titik B (perangkat pelanggan) untuk bandwidth internet & transit; diisi pelanggan; titik A kami dicatat di SAC.
ALTER TABLE service_inquiries ADD COLUMN point_b text NOT NULL DEFAULT '';
ALTER TABLE coverage_checks ADD COLUMN point_b text NOT NULL DEFAULT '';
-- Backhaul: titik A (titik interkoneksi) dipilih pelanggan; titik B = alamat dan koordinatnya.
ALTER TABLE service_inquiries ADD COLUMN point_a text NOT NULL DEFAULT '';
-- Cek coverage mengikuti jenis layanan pada permintaan: GENERAL = fiber optik internet, plus BANDWIDTH dan BACKHAUL.
ALTER TABLE coverage_checks DROP CONSTRAINT coverage_checks_service_check;
ALTER TABLE coverage_checks ADD CONSTRAINT coverage_checks_service_check CHECK (service IN ('GENERAL', 'BACKHAUL', 'BANDWIDTH', 'TRANSIT', 'PARTNERSHIP'));
