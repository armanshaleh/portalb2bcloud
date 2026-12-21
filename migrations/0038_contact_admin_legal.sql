-- Formulir Berlangganan (kanvas): Kontak Pelanggan Keuangan, Administrasi, Legal, Teknis. Hanya menambah nilai enum.
ALTER TYPE contact_type ADD VALUE IF NOT EXISTS 'ADMIN';
ALTER TYPE contact_type ADD VALUE IF NOT EXISTS 'LEGAL';
