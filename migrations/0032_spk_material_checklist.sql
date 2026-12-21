-- SPK sesuai kanvas: tabel perangkat/material + SN, checklist pekerjaan, titik koordinat lokasi.
ALTER TABLE work_orders
    ADD COLUMN IF NOT EXISTS materials   jsonb  NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN IF NOT EXISTS checklist   text[] NOT NULL DEFAULT '{}',
    ADD COLUMN IF NOT EXISTS site_coords text;
