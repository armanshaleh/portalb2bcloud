-- Faktur pajak PPN yang diunggah staf keuangan setelah faktur tagihan lunas (email e-tax).
CREATE TABLE IF NOT EXISTS tax_invoices (
  document_id   uuid PRIMARY KEY REFERENCES billing_documents(id) ON DELETE CASCADE,
  nsfp          text NOT NULL,
  storage_path  text NOT NULL,
  original_name text NOT NULL,
  file_size     bigint NOT NULL,
  uploaded_by   uuid REFERENCES users(id) ON DELETE SET NULL,
  created_at    timestamptz NOT NULL DEFAULT now()
);

-- "Simpan Draf" Verifikasi Lanjutan: berkas disimpan terpisah agar tidak masuk antrean review staf.
CREATE TABLE IF NOT EXISTS verification_drafts (
  customer_id   uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
  doc_type      text NOT NULL,
  storage_path  text NOT NULL,
  original_name text NOT NULL,
  mime_type     text NOT NULL,
  file_size     bigint NOT NULL,
  created_at    timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (customer_id, doc_type)
);
