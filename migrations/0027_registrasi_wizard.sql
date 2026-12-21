-- Wizard registrasi 6 langkah (kanvas Wise Zone, 21 Des 2026): data penanggung jawab, alamat perusahaan lengkap,
-- jenis usaha, grup, tingkat organisasi, dan alamat penagihan. Hanya menambah kolom.
ALTER TABLE customers
  ADD COLUMN IF NOT EXISTS director_birth_place  text,
  ADD COLUMN IF NOT EXISTS director_birth_date   date,
  ADD COLUMN IF NOT EXISTS director_ktp_address  text,
  ADD COLUMN IF NOT EXISTS director_position     text,
  ADD COLUMN IF NOT EXISTS director_phone        text,
  ADD COLUMN IF NOT EXISTS director_email        text,
  ADD COLUMN IF NOT EXISTS city                  text,
  ADD COLUMN IF NOT EXISTS province              text,
  ADD COLUMN IF NOT EXISTS postal_code           text,
  ADD COLUMN IF NOT EXISTS business_type         text,
  ADD COLUMN IF NOT EXISTS company_group         text,
  ADD COLUMN IF NOT EXISTS org_level             text,
  ADD COLUMN IF NOT EXISTS billing_address       text;
