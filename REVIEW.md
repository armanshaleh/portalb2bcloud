# Review: versi lama vs versi Rust

Hasil review kode `armanshaleh/portalb2bcloud` (TanStack Start + Supabase) dan apa yang diperbaiki di
penulisan ulang ini. Bagian terakhir berisi kekurangan yang **masih ada**, baik di versi lama maupun versi baru.

## Keamanan

| # | Masalah di versi lama | Perbaikan |
|---|---|---|
| 1 | Captcha hanya dicek di browser; request langsung ke Supabase melewatinya. | Captcha diverifikasi di server (token HMAC + kedaluwarsa 10 menit) pada login, lupa password dan registrasi. |
| 2 | Tidak ada pembatasan percobaan login dari aplikasi. | Rate limit per IP dan per email (login 8×/15 menit per email), reset password dan registrasi juga dibatasi. |
| 3 | "Remember me" (logout setelah 4 jam idle) hanya diatur `localStorage`; token tetap berlaku di server. | Sesi di server: 30 hari sliding atau 4 jam idle, dicek setiap request. |
| 4 | `bootstrapSuperuser` adalah endpoint publik yang dipanggil setiap halaman login dibuka, membuat akun tanpa password dengan email hardcode. | Diganti perintah CLI `create-superuser` yang wajib password. |
| 5 | Menonaktifkan staff, arsip customer atau reset password tidak langsung memutus sesi aktif (JWT tetap valid sampai kedaluwarsa). | Semua sesi user dihapus saat itu juga. Ganti password sendiri memutus perangkat lain. |
| 6 | File privat dibuka lewat `getFileUrl({ path })`: path dikirim dari browser, keamanan bergantung pada RLS storage. | File diakses lewat ID record (`/files/legal/{id}` dll.); kepemilikan dicek di server. Path traversal diblokir. |
| 7 | Staff mengubah status tiket dan membuat kode E-Pass langsung dari browser (generator di klien). | Diproses di server; E-Pass dibuat dengan CSPRNG; tiket CLOSED tidak bisa diubah lagi. |
| 8 | Tidak ada header keamanan atau CSP. | CSP ketat (tanpa inline script), `nosniff`, `frame-ancestors`, `Referrer-Policy`, dan cek Origin/Referer untuk semua POST (anti-CSRF). |
| 9 | File `.env` berisi project ID dan publishable key Supabase ikut di-commit. | Tidak ada `.env` di repo; `.gitignore` dan `.env.example` disediakan. |
| 10 | Export CSV rentan formula injection (nama customer diawali `=`/`+`). | Sel CSV dinetralkan. |
| 11 | `setCustomerStatus` dan `addAdminNote` tidak memvalidasi input sama sekali (validator hanya meneruskan data). | Semua input divalidasi di server, transisi status eksplisit. |

## Logika bisnis

| # | Masalah di versi lama | Perbaikan |
|---|---|---|
| 12 | Aksi status customer menerima transisi apa saja (mis. suspend akun yang masih pending). | Hanya transisi yang valid: verify (pending/rejected), reject (pending, wajib alasan), suspend (verified), reactivate (suspended). |
| 13 | Invoice bisa dibuat tanpa due date, sehingga pengingat/suspend otomatis tidak pernah jalan. | Invoice wajib punya due date. |
| 14 | Dokumen yang di-approve ulang setelah REJECTED tidak memberi notifikasi ke customer. | Trigger notifikasi juga menangani REJECTED → APPROVED. |
| 15 | Lifecycle tagihan memakai tanggal UTC; filter laporan/audit memotong di `T23:59:59` UTC. | Memakai hari lokal (WIB, bisa diatur `TZ_OFFSET_HOURS`) dengan rentang `[00:00, 00:00 hari berikutnya)`. |
| 16 | Arsip customer dijalankan beberapa panggilan terpisah (rollback parsial). | Satu transaksi: arsip, suspend layanan dan hapus sesi sekaligus. |
| 17 | Hapus kontrak meninggalkan file di storage. | File ikut dihapus. |
| 18 | Customer tidak melihat harga khusus (private price) saat memesan. | Harga khusus ditampilkan di form order. |
| 19 | Tolak pre-order dan tolak dokumen billing boleh tanpa alasan. | Alasan wajib (ditampilkan ke customer/pembuat). |
| 20 | Hitungan uang memakai float JavaScript; kolom `numeric(14,2)` mengizinkan pecahan rupiah. | Aritmetika integer (pembulatan setengah ke atas), uang disimpan `BIGINT` rupiah; qty boleh desimal. |
| 21 | Notifikasi untuk staff mengarah ke halaman `/user/*`; staff tidak diberi tahu soal tiket baru dan pre-order baru. | Link diarahkan sesuai peran; staff dapat notifikasi tiket baru, superuser dapat notifikasi pre-order baru. |
| 22 | Query heartbeat dibatasi 5.000 baris untuk semua monitor sekaligus, sehingga monitor lain bisa kosong. | Diambil per jendela 24 jam tanpa batas gabungan. |
| 23 | URL webhook Uptime Kuma di-hardcode ke domain proyek Lovable. | Dibentuk dari `APP_URL`. |
| 24 | Customer yang mendaftar tidak diberi role `client`. | Role `client` diberikan saat registrasi (dan saat migrasi data lama). |
| 25 | Undangan hanya mengecek email customer, tidak email staff. | Email yang sudah punya akun apa pun ditolak. |
| 26 | Self-hosting tetap butuh Supabase lengkap (Auth, Data API, Storage) dan cron eksternal. | Cukup PostgreSQL. Scheduler lifecycle bawaan; endpoint cron tetap tersedia. |

## Migrasi

- `scripts/migrate-from-supabase.sh` menyalin seluruh data dan mempertahankan nomor ENT/IND, INV/QUO dan TCK
  tanpa mengirim ulang notifikasi.
- Password bcrypt dari Supabase tetap bisa dipakai dan di-upgrade ke Argon2id saat user login.
- Sudah diuji pada database tiruan yang menjalankan 9 migrasi asli: login dengan password lama, invoice lama
  tampil, akun yang di-ban/diarsip tetap terblokir, dan penomoran berlanjut.

## Ditambahkan setelah review

Tiga kekurangan terbesar dari review awal (ada di versi lama juga) sekarang sudah dikerjakan:

1. **Manajemen layanan & inventaris** (`/backend/services`, menu *Services*).
   - Staff membuat layanan untuk customer terverifikasi dari produk katalog atau custom. Harga otomatis memakai
     harga khusus customer bila ada, kode `SVC-26-00001` dibuat otomatis.
   - Inventaris: rack, posisi U, IP address, VLAN dan catatan internal; bisa dicari dari daftar layanan.
   - Status: aktifkan, suspend, aktifkan ulang, terminate (dengan konfirmasi). Transisi divalidasi; layanan
     tidak bisa diaktifkan selama akun customer masih suspended karena tagihan telat.
   - Customer mendapat notifikasi setiap perubahan status dan melihat rack/IP/VLAN-nya di dashboard.
   - Halaman detail menampilkan estimasi pro-rata bulan pertama sebelum aktivasi.
2. **Revisi dokumen billing.** Dokumen yang *Pending approval* atau *Rejected* bisa diedit (item, due date,
   catatan). Total dihitung ulang di server, nomor dokumen tetap, status kembali ke *Pending approval* dan catatan
   revisi dihapus. Tab baru *Needs revision* di Billing; dokumen yang sudah disetujui tidak bisa diedit.
3. **Verifikasi bukti bayar.** Staff menerima atau menolak (wajib alasan) bukti transfer, PPh 23 dan scan
   bertanda tangan. Menerima bukti transfer bisa sekaligus menandai invoice lunas dalam satu transaksi.
   Tab baru *Proofs to verify*. Customer melihat status dan alasan penolakan lalu bisa mengunggah ulang, dan
   mendapat notifikasi atas setiap keputusan.

## Putaran kedua: 10 kekurangan sisanya

1. **Email notifikasi.** Semua notifikasi portal (invoice terbit, pengingat & telat bayar, suspend, tiket dan
   E-Pass, hasil KYC, status layanan, keputusan bukti bayar) dikirim lewat SMTP oleh worker latar belakang dengan
   retry. Untuk customer, PIC billing/teknis ikut di-CC sesuai jenisnya. User bisa mematikan email di *Akun*.
2. **KYC per dokumen.** Staff menyetujui atau menolak tiap dokumen (wajib alasan). Customer yang ditolak bisa
   mengunggah ulang dokumen itu; statusnya kembali ke *Menunggu verifikasi* dan staff diberi tahu.
3. **PDF invoice server-side** (`/files/billing/{id}/pdf`): kop perusahaan, NPWP, item, DPP/PPN/e-Meterai,
   cap LUNAS, info pembayaran dan tanda tangan. Customer hanya bisa mengunduh dokumen miliknya yang sudah terbit.
4. **Invoice berulang otomatis.** Layanan aktif punya *tanggal tagihan berikutnya*. Tiap jam (atau `recurring` /
   tombol di Billing) dibuat satu draft INV per customer berisi periode layanan (+ biaya setup sekali), status
   *Pending approval* agar dicek superuser. Idempoten, tanggal maju sesuai siklus bulanan/kuartalan/tahunan.
5. **2FA TOTP** dengan QR, 8 kode pemulihan sekali pakai, perlindungan replay, reset oleh admin, dan opsi
   `REQUIRE_STAFF_2FA=true` agar staff wajib memakai 2FA.
6. **Rate limiter di PostgreSQL** (tabel `rate_limits`): tahan restart dan berlaku untuk banyak instance.
7. **Captcha lebih kuat:** glyph digambar sebagai path SVG (tanpa teks yang bisa dibaca bot), ada noise, dan tiap
   captcha hanya bisa dipakai sekali (tabel `captcha_nonces`).
8. **Kompresi gambar di browser:** JPG/PNG besar diperkecil (maks. 2000 px) sebelum upload; PDF tidak diubah.
9. **Bahasa Indonesia** sebagai default (±800 teks), bisa diganti ke Inggris dari header atau *Akun*.
10. **IP klien bisa dikonfigurasi:** `TRUST_PROXY=true` mengambil entri paling kanan `X-Forwarded-For` (yang
    ditambahkan proxy sendiri, tidak bisa dipalsukan); `false` memakai IP koneksi langsung.

## Keterbatasan yang masih ada

- **e-Meterai** di PDF hanya kotak penanda. Pembubuhan e-Meterai resmi butuh integrasi API Peruri/distributor
  resmi (berbayar), belum dibuat.
- **Pembayaran online** (virtual account / payment gateway) belum ada; pelunasan masih lewat bukti transfer.
- Beberapa pesan dinamis dari database (mis. isi notifikasi yang dibuat trigger) masih berbahasa Inggris.
- PDF memakai font bawaan Helvetica, jadi karakter di luar Latin dasar tidak tampil sempurna.
