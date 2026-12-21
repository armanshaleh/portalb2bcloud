-- Keputusan 22 Des 2026: seluruh UI portal bawaan bahasa Inggris untuk semua akun (staf dan pelanggan);
-- tiap pengguna bebas pindah ke Bahasa Indonesia lewat pilihan bahasa. Dokumen cetak tetap bahasa Indonesia.
ALTER TABLE users ALTER COLUMN language SET DEFAULT 'en';
UPDATE users SET language = 'en' WHERE language <> 'en';
