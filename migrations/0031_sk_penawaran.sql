-- Editor S&K Penawaran (Pengaturan → S&K Penawaran): satu template per lini/jenis. Kosong = isi bawaan docs/SK_PENAWARAN.md.
CREATE TABLE IF NOT EXISTS quote_terms (
    key        text PRIMARY KEY CHECK (key IN ('CLOUD', 'NETWORK', 'TRANSIT', 'KSO', 'MANAGED')),
    points     text[] NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    updated_by uuid REFERENCES users(id)
);
-- Penawaran yang sudah disetujui menyimpan salinan S&K saat itu; perubahan template hanya untuk penawaran baru.
ALTER TABLE billing_documents ADD COLUMN IF NOT EXISTS terms_snapshot text[];
