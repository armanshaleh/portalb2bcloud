-- Sapaan di Ringkasan: "bergabung" (login pertama habis registrasi), "datang" (login pertama), "datang kembali" (seterusnya).
ALTER TABLE users
  ADD COLUMN IF NOT EXISTS login_count integer NOT NULL DEFAULT 0,
  ADD COLUMN IF NOT EXISTS self_registered boolean NOT NULL DEFAULT false;
UPDATE users SET login_count = 1 WHERE last_sign_in_at IS NOT NULL;
