# Wise Cloud Portal (Rust + PostgreSQL)

Portal B2B PT Arta Teletama Teknologi — *Wise Cloud, Built with Trust.*
Penulisan ulang dari aplikasi lama (TanStack Start + Supabase/Lovable Cloud) menjadi **satu binary Rust**
(axum) dengan **PostgreSQL** biasa. Tidak ada lagi ketergantungan ke Supabase Auth, Data API, Storage, atau Lovable.

| | Versi lama | Versi ini |
|---|---|---|
| Runtime | Node 22 + React SSR | 1 binary Rust (template & aset ikut tertanam) |
| Database | Supabase (Postgres + RLS + Auth + Storage) | PostgreSQL 14+ biasa |
| Login | Supabase Auth, sesi di localStorage | Sesi server (cookie HttpOnly), Argon2id |
| File | Bucket Supabase `legal-documents` | Folder lokal `STORAGE_DIR`, diakses hanya lewat cek hak akses |
| Cron | Wajib cron eksternal | Scheduler bawaan tiap jam (opsional endpoint/CLI) |
| Captcha | Dicek di browser saja | Dicek di server (sekali pakai) + rate limit di PostgreSQL |
| 2FA | Tidak ada | TOTP (Google Authenticator dkk.) + kode pemulihan |
| Bahasa | Inggris | Indonesia (default) & Inggris, bisa diganti per user |

Fitur versi lama: undangan + KYC ENT/IND, verifikasi customer, users & staff, arsip customer,
produk & harga khusus, pre-order → quotation, billing (QUO/INV/PO/FMO/REC, penomoran ATT, DPP 11/12,
PPN 12%, e-Meterai), lampiran pembayaran, lifecycle tagihan (H-7/H-3/H+1/H+7/H+30), tiket + E-Pass,
kontrak ber-watermark, monitor jaringan Uptime Kuma, pengumuman, notifikasi, laporan Excel, CSV Coretax,
audit log, mode gelap.

Fitur baru: manajemen layanan + inventaris rack/U/IP/VLAN, revisi dokumen billing yang ditolak,
verifikasi bukti bayar (terima/tolak, sekaligus tandai lunas), ganti password sendiri, email notifikasi
(billing, tiket/E-Pass, KYC, layanan; ke PIC billing/teknis), penolakan KYC per dokumen + unggah ulang,
PDF invoice server-side (kop, cap LUNAS, kotak e-Meterai, info pembayaran), invoice berulang otomatis dari
layanan aktif, 2FA TOTP, kompresi gambar di browser sebelum upload, antarmuka Bahasa Indonesia.

Daftar perbaikan dan kekurangan yang masih ada: lihat **[REVIEW.md](REVIEW.md)**.

## Kebutuhan

- PostgreSQL 14 atau lebih baru
- Untuk build: Rust stable (`curl https://sh.rustup.rs -sSf | sh`) **atau** Docker
- Reverse proxy HTTPS (Nginx/Caddy/FastPanel) di depan port aplikasi

## Menjalankan

```bash
# 1. Database
sudo -u postgres psql -c "CREATE USER portal WITH PASSWORD 'ganti-ini';" -c "CREATE DATABASE portal OWNER portal;"

# 2. Konfigurasi
cp .env.example .env && chmod 600 .env
#   isi DATABASE_URL, APP_SECRET (openssl rand -hex 32), APP_URL, STORAGE_DIR, dst.

# 3. Build & superuser pertama
cargo build --release
./target/release/wisecloud-portal migrate
./target/release/wisecloud-portal create-superuser --email arman@artawise.com --name "Arman"

# 4. Jalankan
./target/release/wisecloud-portal serve
```

Migrasi database dijalankan otomatis setiap start, jadi `migrate` hanya untuk persiapan awal atau CI.

### Perintah CLI

| Perintah | Fungsi |
|---|---|
| `serve` (default) | Menjalankan web server + scheduler tiap jam |
| `migrate` | Menerapkan migrasi lalu keluar |
| `create-superuser --email … [--name …]` | Membuat/mempromosikan superuser (password dari `SUPERUSER_PASSWORD` atau prompt) |
| `lifecycle` | Menjalankan lifecycle tagihan sekali (untuk system cron bila `INTERNAL_SCHEDULER=false`) |
| `recurring` | Membuat draft invoice berulang untuk layanan aktif yang jatuh tempo sekali |

### Deploy dengan systemd (mis. server RHEL/AlmaLinux)

```bash
sudo useradd --system --home /opt/wisecloud-portal wiseportal
sudo mkdir -p /opt/wisecloud-portal /var/lib/wisecloud-portal/storage
sudo cp target/release/wisecloud-portal .env /opt/wisecloud-portal/
sudo chown -R wiseportal: /opt/wisecloud-portal /var/lib/wisecloud-portal
sudo cp deploy/wisecloud-portal.service /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now wisecloud-portal
```

Contoh Nginx ada di `deploy/nginx.conf` (penting: `client_max_body_size 60m` untuk upload KYC,
dan header `X-Forwarded-For` diisi oleh proxy). Jangan expose port aplikasi langsung ke internet.

### Deploy dengan Docker

```bash
cp .env.example .env    # isi APP_SECRET, APP_URL, dst. + POSTGRES_PASSWORD
docker compose up -d --build
docker compose exec portal wisecloud-portal create-superuser --email arman@artawise.com
```

### Backup

Backup **dua hal bersamaan**: database (`pg_dump`) dan folder `STORAGE_DIR` (dokumen KYC, bukti bayar, kontrak).

## Integrasi

- **Uptime Kuma** — buat notifikasi *Webhook* (JSON) ke `https://<APP_URL>/api/public/uptime/webhook`
  dengan header `Authorization: Bearer <UPTIME_KUMA_WEBHOOK_SECRET>`, lalu isi Kuma ID di menu Network monitor.
- **Lifecycle tagihan** — otomatis tiap jam. Alternatif: `POST /api/public/cron/billing-lifecycle`
  dengan `Authorization: Bearer <CRON_SECRET>`, atau `wisecloud-portal lifecycle` dari cron.
- **Email** — isi `SMTP_*` untuk link reset password. Tanpa SMTP, admin tetap bisa set password dari menu Users.

## Migrasi dari Supabase / Lovable Cloud

1. Siapkan database baru yang kosong, jalankan `wisecloud-portal migrate`.
2. Salin data (butuh connection string database lama dan akses superuser di database baru):
   ```bash
   OLD_DATABASE_URL='postgres://postgres.[ref]:[password]@...supabase.com:5432/postgres' \
   DATABASE_URL='postgres://postgres@localhost/portal' \
   ./scripts/migrate-from-supabase.sh
   ```
   Nomor customer/dokumen/tiket tetap sama, notifikasi tidak dikirim ulang, dan **password lama tetap berlaku**:
   hash bcrypt Supabase diterima lalu otomatis di-upgrade ke Argon2id saat user login.
3. Salin isi bucket `legal-documents` ke `STORAGE_DIR` **dengan struktur path yang sama** (`{user_id}/{file}`),
   misalnya lewat endpoint S3 Supabase:
   ```bash
   aws s3 cp s3://legal-documents "$STORAGE_DIR" --recursive \
     --endpoint-url https://<project-ref>.supabase.co/storage/v1/s3 --region <region> --profile supabase
   ```
4. Superuser lama yang dibuat tanpa password (bootstrap lama): jalankan `create-superuser --email …` untuk memberi password.
5. Arahkan DNS/proxy ke portal baru. Semua user perlu login ulang (sesi lama tidak dibawa).

> Catatan: pada Lovable Cloud, connection string database dan kunci S3 mungkin tidak bisa diakses langsung.
> Jika begitu, minta export database + storage dari Lovable, atau pindahkan proyek ke akun Supabase sendiri dulu.

## Pengembangan & pengujian

```bash
cargo test                       # 30 unit test (Coretax, lifecycle, recurring, TOTP RFC 6238, captcha, i18n, IP, dll.)

# Uji end-to-end (191 cek) terhadap server dengan DB kosong + superuser.
# Jalankan SMTP sink lokal agar email bisa diperiksa, dan set CAPTCHA_DISABLED=true, SMTP_HOST=127.0.0.1,
# SMTP_PORT=2525, SMTP_SECURITY=none, EMAIL_INTERVAL_SECS=2 di .env server uji.
python3 tests/smtp_sink.py /tmp/mails.jsonl &
BASE=http://127.0.0.1:3000 SINK=/tmp/mails.jsonl python3 tests/e2e.py
```

Struktur:

```
src/main.rs            CLI, server, scheduler
src/auth.rs            sesi & extractor peran (Staff, Manager, Client)
src/security.rs        Argon2id/bcrypt, captcha, rate limit, token, TOTP
src/i18n.rs            terjemahan (i18n/id.json)
src/calc.rs            DPP/PPN/e-Meterai, pre-order, lifecycle, pro-rata
src/storage.rs         validasi & penyimpanan file privat
src/routes/            public, client (/user), staff, ops & services (/backend), shared, api,
                       jobs (email & invoice berulang), billing_pdf
migrations/            skema PostgreSQL + trigger (penomoran, guard, notifikasi)
templates/, static/    HTML (minijinja), CSS, JS kecil — tertanam di binary saat build
scripts/               migrasi data dari Supabase
```
