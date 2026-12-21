-- Produk: Tampil di Portal (Publik/Privat). Kategori: template S&K penawaran (kanvas "S&K General/Transit/KSO").
ALTER TABLE products ADD COLUMN IF NOT EXISTS is_public boolean NOT NULL DEFAULT true;
ALTER TABLE product_categories ADD COLUMN IF NOT EXISTS sk_template text NOT NULL DEFAULT 'GENERAL'
    CHECK (sk_template IN ('GENERAL', 'TRANSIT', 'KSO'));
UPDATE product_categories SET sk_template = 'TRANSIT' WHERE service_line = 'NETWORK' AND lower(name) LIKE '%transit%';
UPDATE product_categories SET sk_template = 'KSO' WHERE service_line = 'NETWORK' AND (lower(name) LIKE '%kso%' OR lower(name) LIKE '%kerja sama%');
