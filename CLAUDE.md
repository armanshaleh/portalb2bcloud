# CLAUDE.md: Wise Zone (serah terima ke SvelteKit)

Portal B2B **Wise Zone** milik PT Arta Teletama Teknologi (kode dokumen `ATT`).
Backend Rust (axum 0.8, sqlx, Postgres, minijinja) di `src/`. Frontend baru SvelteKit di `web/`, dikerjakan di branch `svelte`.
Spesifikasi bisnis lengkap ada di `docs/REVISI-WISE-ZONE.md`. File ini berisi aturan kerja dan keputusan desain yang sudah disepakati.

## Sumber desain
- Semua halaman (staf + pelanggan, desktop/tablet/HP, terang/gelap) ada di kanvas Claude Design
  "Wise Zone - semua halaman": https://claude.ai/artifact/6VYMedTwwySSzdHhzCWfE8
- Kanvas adalah acuan tampilan. Bila kode dan kanvas berbeda, ikuti kanvas, lalu tanyakan bila ragu.
- Kerjakan per grup kanvas (Utama, Penjualan, Pelanggan, Layanan, Keuangan, Operasional, Sistem, Portal pelanggan).

## Cara kerja
- Skill **Ponytail** level **lite** aktif untuk project ini (`.claude/skills/ponytail/SKILL.md`): bangun yang diminta dengan perubahan sekecil mungkin yang tetap lengkap, sebut opsi yang lebih kecil dalam satu baris, akhiri balasan dengan apa yang tidak dicek/risikonya. Validasi, keamanan, aksesibilitas, dan aturan di file ini tetap berlaku.
- Skill **caveman** aktif untuk project ini (`.claude/skills/caveman/SKILL.md`): balasan di chat singkat (jawaban dulu, tanpa basa-basi), semua fakta teknis tetap utuh, tetap bahasa Indonesia. Tidak berlaku untuk kode, komentar, commit, dokumen, dan pertanyaan ke user (kalimat lengkap). Matikan dengan "stop caveman".
- Tanya dan konfirmasi dulu sebelum mengerjakan. Untuk pilihan UI, tunjukkan gambar tiap opsi sebelum minta dipilih.
- Push ke `svelte` dan `main` (user sudah menyetujui merge ke `main` setiap kali; Easypanel deploy dari `main`, tombol Deploy diklik user). Jangan sentuh `rust` tanpa persetujuan.
  `git -c push.negotiate=true push -q origin HEAD:svelte && git -c push.negotiate=true push -q origin HEAD:main`
- Revisi yang dikirim satu per satu dikumpulkan dulu; dikerjakan semua setelah user bilang "kerjakan".
- Perubahan UI diterapkan ke semua elemen sejenis di semua halaman, lalu dicek di HP, tablet, dan desktop.
- Identitas commit: `git -c user.name="Claude" -c user.email="noreply@anthropic.com" commit ...`

## Rahasia dan data
- Nomor rekening pribadi Direktur tidak boleh ada di kode/GitHub; hanya di pengaturan/DB. Di mockup: `[NOMOR REKENING]`.
- Jangan commit contoh dokumen berisi data customer atau nomor rekening.
- Gambar template tanda tangan bersifat privat: tidak disajikan publik, tidak di GitHub.
- `.env` tidak pernah di-commit. Password SMTP disimpan terenkripsi dengan kunci dari `APP_SECRET`;
  `APP_SECRET` tidak boleh diganti setelah ada data terenkripsi.

## Aturan Svelte
- Svelte 5 runes: `$props()`, `$state()`, `$derived()`. Jangan pakai `$effect` untuk nilai yang bisa dihitung dengan `$derived()`.
- Tulis **Kontrak Layout** (struktur, breakpoint, perilaku teks panjang) sebelum kode `.svelte`.
- Layout dengan flex/grid + `gap`. Tanpa posisi absolut atau margin negatif untuk tata letak utama.
- Teks panjang: `min-w-0` + `truncate` (atau `line-clamp`).
- Skala z-index tetap: konten 0, header sticky 20, drawer/modal/dialog 50, toast 60.
- Breakpoint: HP < 768, tablet `md:`, desktop `lg:`.
- Ikon garis konsisten (Tabler), tanpa emoji. Tombol ikon wajib `aria-label`.

## Pola UI yang sudah disepakati
- **Tombol kembali**: celah 12px kiri / 10px kanan di semua perangkat.
- **Toolbar daftar** (Tagihan, Pengadaan, Pelanggan, Akun Staf, Log Audit): tab di kiri, tombol utama kanan atas;
  tombol sekunder kiri bawah; "Per halaman" dropdown di kanan; pager bawah (jumlah kiri, navigasi kanan).
  HP: tab jadi dropdown filter; tombol sekunder jadi ikon bila ada dropdown per halaman.
- **Log Audit**: tab jenis (Semua/Tagihan/Tiket/Pengguna) + Ekspor CSV di kanan atas; baris kedua rentang tanggal, cari, Terapkan.
- **Bar simpan di HP**: 2 baris (total di atas, tombol dibagi rata di bawah). Tombol Batal merah (danger-ghost).
- **Aksi outline di header HP** jadi ikon; aksi hapus jadi ikon merah (contoh: Hapus Monitor).
- **Notifikasi**: popup maks 5 item tanpa "Tandai Semua Dibaca"; halaman penuh punya tab + "Tandai Semua Dibaca" (ghost) dan tanggal lengkap.
- **Detail**: nilai kartu key-value rata kanan (Kontak, Identitas, Status).
- **Kata sandi**: semua form kata sandi punya ikon mata, checklist syarat (min 8, huruf besar, huruf kecil, angka; karakter khusus opsional),
  bar kekuatan (Ganti Kata Sandi), dan "Kata sandi cocok". Aturan server sudah sama: `util::password_problem` (8–72 karakter).
- **Alamat kantor (Pengaturan)**: 3 kotak tetap (default Head Office, Registered Office, NOC); nama kantor dan alamat bisa diubah,
  alamat kosong = kantor tidak dicetak. Semua alamat dicetak di footer dokumen (maks 4 baris). Kop surat hanya logo + kontak (tanpa tulisan nama PT); tidak ada isian "Kop surat" di Pengaturan.
  Backend sudah punya `CompanySettings.offices` (label + address).
- **KYC pelanggan**: Foto NPWP, Foto KTP Direktur (hanya JPG/PNG, maks 2 MB); Akta Pendirian, NIB, SK Kemenkumham (hanya PDF, maks 10 MB). Semua berkas tetap dikompres sistem.

## Konfirmasi aksi berbahaya (wajib)
Setiap aksi yang menghapus, menghentikan, menyembunyikan, atau menolak sesuatu memakai dialog konfirmasi (`Dialog.svelte`, role `alertdialog`).
- **Berat / permanen** → wajib ketik kode dulu; tombol merah nonaktif sampai kode cocok.
  Hapus Monitor (ketik nama monitor), Hentikan Layanan (ketik kode SVC), Batalkan SPH (ketik nomor urut QUO, mis. `0001`).
- **Ringan / bisa dipulihkan** → dialog biasa (Batal + tombol merah).
  Tangguhkan Layanan, Tangguhkan Pelanggan, Nonaktifkan Staf, Tolak Pesanan / Tolak Tiket (dengan Alasan opsional), Tarik Pengumuman.
- Isi dialog: judul pertanyaan yang menyebut objeknya, satu kalimat akibatnya (bisa dipulihkan atau tidak).
- Label tombol merah pendek (Hapus, Hentikan, Tangguhkan, Nonaktifkan, Tolak, Tarik, Batalkan); di HP tombol berdampingan sama lebar.
- Aksi baru yang sejenis ikut aturan ini walau belum digambar di kanvas.
- **Setelah berhasil**: toast (kanan bawah desktop; di atas bottom bar pada tablet/HP) dengan tombol **Urungkan**.
- **Jalan kembali**: tab Nonaktif berisi tombol "Aktifkan kembali" (staf); layanan Ditangguhkan punya banner + tombol "Aktifkan Lagi".

## Alur dokumen (keputusan 17 Des 2026)
> Sebagian sudah diganti oleh **Keputusan 21 Des 2026** di bagian akhir file ini (alur final per lini, tanpa FAB/BAA/MSA untuk Managed). Bila bertentangan, ikuti keputusan 21 Des.
- **BA dihapus** untuk Network dan Managed (termasuk BA ke-2 perubahan layanan).
- **Wise Network**: SPH → FAB (lokasi, PIC, jadwal pemasangan, cara bayar OTC lunas/termin 50-30-20) → invoice OTC → SPK → BAA → uji coba 7 hari → BAST → tagihan bulanan → PKS.
- **Wise Managed** (tanpa FAB): SPH (jenis barang saja / dengan instalasi; pelanggan pilih cara bayar saat menyetujui: lunas / 50-30-20 / DP 70% + 30%) → bayar → SPK → BAA → BAST. Barang saja: SPH → bayar → BAST barang.
- **Perubahan layanan**: SPH baru bertanda "Perubahan layanan"; tombol "Buat SPH Perubahan" di Detail Layanan.
- BA sudah dihapus dari alur (22 Des 2026): Formulir Berlangganan berisi jadwal pemasangan (`install_date`/`install_time`) dan cara bayar biaya instalasi Network (FULL / STAGED 50-30-20, dipilih pelanggan); setelah SOF ditandatangani faktur instalasi langsung dibuat (`after_signed` FAB → `create_otc_invoices(fab, "BA")`), SPK diterbitkan dari SOF (`work_orders.ba_id` = id SOF), SAC/SHC/MSA anak SOF. BA lama yang sudah ada tetap jalan; catatan pesanan internal Wise Managed (tanpa nama/dokumen BA di UI).

## BAST otomatis (Wise Network)
- Uji coba 7 hari setelah BAA. Portal pelanggan (Ringkasan) menampilkan kartu "Layanan dalam uji coba": progress hari,
  tanggal BAST otomatis, tombol Laporkan Kendala dan Setujui BAST.
- Tanpa respons sampai uji coba habis → BAST sah otomatis, tagihan bulanan mulai. Tiket kendala yang masih terbuka menahan
  BAST otomatis; setelah tiket ditutup uji coba +3 hari. Notifikasi ke pelanggan hanya saat BAST sah (email + PDF).
- Detail Layanan staf: kartu Status menampilkan Uji Coba, BAST (otomatis/ditahan), dan banner bila ditahan.
- PDF BAST: kolom tanda tangan pelanggan → "Disahkan otomatis [tanggal]: masa uji coba berakhir tanpa keluhan" + ref audit.

## Istilah dan penomoran
Dokumen memakai **nama & kode Inggris** (keputusan 17 Des 2026); **UI portal tetap bahasa Indonesia**:
- Teks, keterangan & judul halaman → nama lengkap: Surat Penawaran Harga, Formulir Akses Berlangganan, Faktur Tagihan,
  Surat Perintah Kerja, Berita Acara Aktivasi. BAST dan PKS tetap singkatan.
- Tempat sempit (menu, badge, kolom tabel, tombol) → singkatan: SPH, FAB, Faktur, SPK, BAA, BAST, PKS.
  Contoh menu: "Prospek & SPH", "SPK", "Tagihan & Faktur"; tombol "Buat SPH", "Setujui SPH".
| Istilah UI (Indonesia) | Judul dokumen / PDF | Kode nomor |
|---|---|---|
| Surat Penawaran Harga (SPH) | QUOTATION | `QUO-ENT/ATT/26/XII/0001` |
| Formulir Akses Berlangganan (FAB) | SERVICE ORDER FORM | `SOF-ENT/ATT/...` |
| Faktur Tagihan (Faktur) | INVOICE / KUITANSI (lunas) | `INV-ENT/ATT/...` |
| Surat Perintah Kerja (SPK) | WORK ORDER | `WO/ATT/26/XII/0001` |
| Berita Acara Aktivasi (BAA) | SERVICE ACTIVATION CERTIFICATE | `SAC-ENT/ATT/...` |
| Berita Acara Serah Terima (BAST) | SERVICE HANDOVER CERTIFICATE | `SHC-ENT/ATT/...` |
| Perjanjian Kerja Sama (PKS) | MASTER SERVICE AGREEMENT | `MSA-ENT/ATT/...` |
- PKS = MSA (satu dokumen); di portal pelanggan kartu Perjanjian berisi MSA + SLA.
- Judul dokumen rata kanan di bawah kontak kop; logo kop sesuai lini (Tagline / Network / Cloud / Managed).
- Logo kop **permanen** (aset tetap di repo `assets/pdf/`), tidak bisa diganti lewat Pengaturan.
- **Tanpa Circuit ID**: layanan cukup memakai kode SVC-….
- **Log Audit tidak mencatat IP address** (keputusan 17 Des 2026).
- **Hasil tes aktivasi** (redaman, speedtest, ping) dilampirkan sebagai **file/foto di SAC**, bukan isian form.
- **Email di kop otomatis per jenis dokumen**: QUO → Email Sales, INV → Email Billing, PO → email procurement. Email yang kosong → alamat **no-reply** (bukan Billing). Alamat no-reply permanen di sistem (konfigurasi server), tidak ada di Pengaturan.
- **Urutan kantor default** di Pengaturan: Head Office, Registered Office, NOC.
- **Telepon di Pengaturan bisa banyak nomor**: satu kolom per nomor (× untuk hapus) + tombol "Tambah nomor"; di kop dicetak dipisah " / ".
- **Titik koordinat** diisi pelanggan saat mengisi SOF lewat peta dengan pin (+ tombol "Lokasi saya"); tampil di SOF, Detail Dokumen, dan Detail SPK dengan tautan "Buka di Maps".
- Penomoran sesuai kanvas (migrasi 0036, 21 Des 2026, hanya dokumen baru; nomor lama tetap): bulan angka 2 digit - `QUO-ENT/ATT/26/12/0001`, `INV-…`, `SOF-…` (doc_kind FAB), `SAC-…` (BAA), `SHC-…` (BAST), `MSA-…` (PKS), `WO/ATT/26/12/0001`, `PO/ATT/26/12/0001`. Kode internal `doc_kind` tetap FAB/BAA/BAST/PKS; catatan pesanan internal (Managed) memakai nomor penawaran.
- Terjemahan Inggris UI (i18n): SPH → Quotation, SPK → Work Order, FAB → Service Order Form, BAA → Service Activation Certificate,
  BAST → Service Handover Certificate, PKS → Master Service Agreement.
- Menu staf: Ringkasan; Penjualan (Prospek & SPH, Pesanan, Produk & Harga); Pelanggan; Layanan (SPK, Layanan Aktif, Dokumen Layanan);
  Keuangan (Tagihan, Pengadaan Vendor, Laporan); Operasional (Tiket Support, Monitor Jaringan, Pengumuman); Sistem (Akun Staf, Log Audit, Pengaturan).
- Pro-rata: `bulanan * (hari_dalam_bulan - tanggal + 1) / hari_dalam_bulan`, dibulatkan (lihat `src/calc.rs`).

## Gaya bahasa UI (keputusan 18 Des 2026)

- **Dilarang memakai titik tengah** (U+00B7) di halaman, dokumen PDF, email, notifikasi, maupun canvas (terlihat seperti buatan AI). Daftar/baris info pakai koma; judul "kode - nama" dan subjek email pakai tanda hubung; termin ditulis 50/30/20.
- Dilarang juga memakai tanda pisah panjang (U+2014); pakai tanda hubung "-", termasuk untuk isian kosong.
- Bahasa Indonesia baku dan sopan (Anda), kalimat lengkap. Pakai "jika", bukan "kalau"; "agar", bukan "supaya".
- Istilah wajib: **kata sandi** (bukan password), **tautan** untuk alamat web (bukan link), **uji coba** (bukan trial; badge "Uji Coba"),
  **pemeliharaan** (bukan maintenance), **pembaruan/peningkatan** (bukan upgrade), **masuk / terakhir masuk** (bukan login),
  **tindak lanjut** (bukan follow-up), **khusus** (bukan custom/spesial), **pemantauan** (bukan monitoring), **rak** (bukan rack).
- Tetap: "link" untuk istilah jaringan (link putus, link up, uji link, Link Dedicated); "Upgrade / Downgrade" di form ubah layanan;
  "support" (Tiket Support); nama produk & istilah teknis (Remote Hands, Colocation, Uptime, Webhook, OPEX/CAPEX/HPP, NET 30, Attn).
- **Huruf kapital**: judul, label isian, tombol, tab & kolom tabel → Huruf Besar Tiap Kata (kata sambung dan/di/ke/dari/untuk/dalam/per/yang/oleh tetap kecil),
  mis. "Tanggal Terbit", "NPWP Perusahaan", "Lampiran (Opsional)", "Jeda Antar Email (per Akun)".
  Teks penjelasan (subjudul, keterangan, isi dialog, banner, email) → kapital hanya di awal kalimat; nama dokumen di tengah kalimat huruf kecil
  ("…mengirim surat penawaran harga", "kop faktur tagihan"), kecuali di naskah perjanjian (MSA). Baris meta ", ": segmen setelah koma huruf kecil
  ("Wise Cloud, triwulanan, rak DC1-R06"). Judul berbentuk kalimat/pertanyaan tetap kalimat biasa ("Tolak pesanan ini?", "Belum ada tiket").
  Kategori tiket nama tetap Title Case (Bantuan Teknis, Barang Masuk, Kunjungan DC).
- Label akun pengirim no-reply di UI = **Sistem** ("Sistem, no-reply@wise.net.id", "Tes Sistem", "Lewat Sistem").
- Pengaturan > Perusahaan (desktop): grid 2 kolom - Telepon | (Website + NPWP), lalu Email Sales | Billing, Finance | Procurement;
  label di atas, keterangan di bawah isian. Telepon **maks 4 nomor** (tampil 2 kolom di desktop; tombol Tambah hilang di 4).
  Alamat kantor **maks 3 kantor**, maks 4 baris per alamat. Tablet & HP: 1 kolom.
- Footer email no-reply: "Email ini dikirim dari no-reply@wise.net.id. Mohon jangan membalas email ini."
- Jam pemeliharaan contoh (20 Des 2026): 01:00–03:00 WIB, sama di pengumuman, notifikasi, dan halaman Sedang Pemeliharaan.

## Halaman tambahan di canvas (Des 2026)
- Klien: Layanan Saya (daftar + detail), Akun (profil perusahaan, PIC, ganti kata sandi, 2FA, preferensi).
- Auth: Atur Kata Sandi Baru (reset) dengan bar kekuatan kata sandi.
- Grup "Dokumen Cetak" (A4): QUOTATION, SERVICE ORDER FORM, INVOICE, KUITANSI, WORK ORDER, SAC, SHC, MSA - pakai kop baru (logo per lini, kontak kanan atas, footer 3 kantor).
- Mode gelap tambahan: customer, service, settings, tickets, c-invoice, c-contracts, c-services.
- Service Inquiry: permintaan klien TERDAFTAR untuk kebutuhan yang belum ada di katalog. Klien: tab "Service Inquiry" di Pesan Layanan (Lini, Kebutuhan, Lokasi, Target aktif, Lampiran) + daftar "Inquiry Saya". Staf: tab "Inquiry" di Penjualan → Pesanan (Tolak / Buat SPH). Tanpa nomor dokumen, tanpa cetak. Prospek (belum terdaftar) TIDAK punya tahap Inquiry.
- PURCHASE ORDER (PO/ATT/…): PO keluar ke vendor. Kop logo perusahaan, email procurement@artawise.com, data vendor + NPWP, item/total/terbilang, alamat kirim, tanggal dibutuhkan, syarat bayar, faktur vendor ke procurement dengan nomor PO, TTD Dibuat oleh + Disetujui oleh.
- Pengirim email (dan email di kop PDF): sistem (undangan, reset, kode masuk, notifikasi tiket/inquiry, BAST disahkan) = Sistem, no-reply@wise.net.id (permanen, tidak di Pengaturan); QUO = sales@; INV + pengingat jatuh tempo = billing@; PAID INVOICE + faktur pajak = finance@; PO = procurement@. Pengaturan → Email punya 5 isian: Sales, Billing, Finance, Procurement, Legal. Template email gaya kartu (logo per lini, tombol biru, lampiran PDF, footer 3 kantor) ada di grup "Template Email" pada canvas.

## Disepakati untuk dikoding (Svelte + Rust)
- Mode gelap: otomatis untuk SEMUA halaman lewat token tema. Canvas hanya memuat 3 contoh (Ringkasan staf, Ringkasan klien, Pengaturan).
- 2FA = aplikasi authenticator (TOTP, sudah ada di src/security.rs). Tidak ada email kode masuk.
- Tampilan kosong: setiap daftar punya empty state + 1 tombol aksi (contoh: Layanan Saya, Tagihan, Tiket klien).
- Halaman sistem: 404, sesi berakhir (4 jam tanpa aktivitas), 403 tidak punya akses (sebut level minimal), Sedang Pemeliharaan (layanan jaringan tetap jalan).
- Notifikasi Service Inquiry: sales dapat notifikasi + email saat inquiry masuk; klien dapat notifikasi saat SPH untuk inquiry-nya dibuat.
- Pengaturan → Email: redesign dari templates/staff/settings.html (banner no-reply + tes kirim + jeda antar email; 4 kartu mailbox Sales/Billing/Finance/Procurement dengan toggle "Kirim dari Mailbox Ini", host/port/keamanan/username/kata sandi, Kirim Tes/Simpan; Antrean Email hanya email yang belum terkirim - lihat aturan Antrean Email di bawah).
- Tombol Unduh PDF / Cetak di halaman detail membuka PDF dokumen dengan kop (QUO, SOF, INV, WO, PO).
- Perubahan kode Rust yang wajib: hapus BA; kode dokumen QUO/SOF/INV/WO/SAC/SHC/MSA/PO; BAST otomatis setelah uji coba 7 hari (ditahan tiket keluhan, +3 hari setelah tiket ditutup); Service Inquiry (klien terdaftar, di luar katalog); pengirim email per jenis dokumen + fallback no-reply (bukan billing); email Finance untuk PAID INVOICE & faktur pajak.
- Ditunda: payment gateway (VA/QRIS), e-meterai (MSA sudah punya kotak "Tempat e-meterai").
- **Isi dokumen cetak (keputusan 18 Des 2026)**:
  QUO: terbilang, Syarat & Ketentuan sesuai template kategori (docs/SK_PENAWARAN.md), TTD "Hormat kami" sales.
  INV & PAID INV: Periode + Referensi (SVC, SOF) di kepala, terbilang, TTD Finance; cap LUNAS di kiri.
  SOF: Subtotal/DPP/PPN/Total + terbilang, tabel termin OTC (50% sebelum pemasangan, 30% setelah BAA, 20% setelah BAST, dalam Rp termasuk PPN), Masa Kontrak 12 bln sejak BAST, SLA 99,5%.
  WO: tabel perangkat/material + SN, checklist pekerjaan, jam mulai/selesai, TTD Teknisi + PIC Lokasi.
  SAC: spesifikasi (bandwidth, IP publik, VLAN, perangkat+SN) + tabel hasil tes (redaman, unduh, unggah, latensi ke CPE, packet loss, standar, Lulus) + lampiran.
  MSA: 2 halaman A4, 12 pasal (definisi, lingkup, masa berlaku, tagihan, SLA & kredit, kewajiban, kerahasiaan, kahar, penghentian, hukum PN Jakarta Utara, lain-lain); nomor halaman di bawah tanggal. Naskah contoh - wajib direview legal.
- **Penawaran Harga (QUO, judul cetak "PENAWARAN HARGA")** - 2 versi, nomor sama formatnya:
  calon pelanggan → Kepada: nama PIC, nama PT, no HP, email; pelanggan terdaftar → + alamat & NPWP.
  Tabel item: SKU (maks 5 karakter), Deskripsi (nama produk + baris deskripsi produk), Jml, Harga Satuan, Disc (% + Rp), Jumlah.
  Kiri tabel total: Tanggal Mulai Layanan, Pembayaran (siklus), Lokasi Layanan + koordinat. Total: Subtotal, Diskon (total), DPP 11/12, PPN 12%, Total + terbilang.
  Syarat & Ketentuan: isi final per lini/template ada di docs/SK_PENAWARAN.md (lihat bagian "S&K Penawaran" di bawah).
  TTD 2 kolom sejajar: kiri "Hormat kami" (sales), kanan "Disetujui oleh" (pelanggan: Nama & Jabatan, Tanggal). Isi panjang boleh lanjut ke halaman 2 (TTD pindah).
- **Produk**: form Tambah/Ubah Produk - SKU (maks 5, huruf besar+angka, unik), Nama, Deskripsi (tampil di penawaran), Lini, Kategori, Harga, Satuan, Biaya Setup,
  Tampil di Portal **Publik** (katalog portal, bisa dipesan) / **Privat** (hanya staf: penawaran & harga khusus), Aktif.
- SLA: Wise Cloud 99,5%; Wise Network General & KSO 99%; Transit 95%–99,5% sesuai paket di SOF; Wise Managed tanpa SLA uptime. MSA Pasal 10: denda dikecualikan bila penghentian karena masalah teknis Pihak Pertama.
- **Batas isi dokumen cetak (semua dokumen)**: batas tak terlihat di y 1014px (28px di atas footer, margin kiri 68 → kanan 73) = batas isi.
  Isi berhenti ≤ 1008px. Kalau melebihi → lanjut ke halaman 2 (kop, judul, nomor, footer, garis, ornamen/paraf sama; "Halaman X dari Y" di samping tanggal);
  baris tabel & poin S&K tidak terpotong, blok tanda tangan selalu utuh (pindah halaman bila tidak muat). Generator PDF wajib menerapkan ini.
  Contoh di canvas: Penawaran Harga pelanggan terdaftar = 2 halaman (TTD di halaman 2).
- Blok Kepada semua dokumen cetak: nama PT **tebal** (warna teks biasa), baris lain normal.
- **Format tanda tangan (semua dokumen cetak)**: blok 220px, judul (bold) → nama PT → ruang tanda tangan 70px → garis → "**Nama**, Jabatan" satu baris; tanpa tanggal.
  Dua pihak: kiri & kanan simetris, kanan rata margin kanan. Satu pihak (INV, PAID INV): blok di kanan. Penawaran Harga: kiri "Hormat kami," (sales), kanan "Disetujui oleh," + PT pelanggan + garis kosong.
  Garis batas footer (y 1014px) TIDAK terlihat - hanya batas isi.
- **Footer & ornamen dokumen cetak**: footer 3 kantor persis seperti diketik di Pengaturan (1 baris per baris alamat, nowrap, 9,3px),
  ornamen pojok kanan bawah turun 25px (bottom:-25px). Board dokumen cetak tinggi 1123px (pas A4).
  MSA: tanpa ornamen; di kanan footer kotak paraf menyatu "Paraf Pihak I | Paraf Pihak II", rata margin kanan, di setiap halaman.
- **Email kop per dokumen**: QUO = sales@, INV = billing@, PAID INV + faktur pajak = finance@, PO = procurement@, SOF/WO/SAC/SHC/MSA = **legal@artawise.com**.
  Pengaturan punya 5 email (Sales, Billing, Finance, Procurement, Legal); Pengaturan Email punya 5 kartu mailbox.
- Halaman Akun staf & klien memakai komponen kartu yang SAMA (Svelte: satu komponen per kartu): kolom kiri = identitas (Profil + Template Tanda Tangan untuk staf / Profil Perusahaan + PIC untuk klien), kolom kanan = Ganti Kata Sandi → Autentikasi Dua Faktor → Preferensi. Pola kartu: judul + badge status di kanan, teks keterangan, tombol aksi rata kanan di bawah. 2FA staf wajib (contoh: Aktif + Kode Cadangan), klien opsional (Aktifkan 2FA).
- Filter daftar: tablet/desktop = tab; HP = SELALU dropdown (label "Nama (jumlah)"). Jangan ada tab yang kepotong di HP.
- Header detail di HP: kode dokumen satu baris penuh, badge di baris bawahnya, ikon Unduh/Cetak di bar atas (seperti ikon hapus).
- Baris daftar: judul = nama (layanan/tiket/dokumen), baris kedua = kode tebal, info (TANPA harga), harga + badge status sejajar di kanan bawah. Tombol utama di kaki kartu selalu ukuran normal, rata kanan.
- Istilah UI selalu bahasa Indonesia: Bulanan/Triwulanan/Tahunan, unit, Persetujuan, Unggah. "Menunggu Persetujuan" selalu badge kuning (warning).
- Nominal uang (Rp …) di kartu/daftar/detail portal selalu tebal (font-weight 700, warna teks utama). Di Svelte: komponen <Money> / class .rp. Dokumen PDF tidak ikut aturan ini.
- Daftar label–nilai (kartu Profil, Identitas, Detail Layanan, Info Tiket, Lokasi, dll.): label kiri, NILAI SELALU RATA KANAN, kolom label selebar isinya (grid auto 1fr). Berlaku di semua halaman & semua ukuran layar.
- Setiap kartu daftar punya judul + keterangan jumlah (mis. "Dokumen Tagihan, 5 dokumen"). Form juga berjudul kartu.
- Tombol di kaki kartu selalu ukuran normal (bukan kecil), rata kanan, tanpa garis pemisah di atasnya.
- Kartu sempit (kolom samping): baris daftar otomatis menumpuk (harga+badge pindah ke bawah) dan tab otomatis jadi dropdown bila tidak muat (pakai container query, bukan lebar layar).
- Total di bawah tabel item (Subtotal/DPP/PPN/Total/Nilai proyek) selalu komponen totals yang sama, angka terakhirnya sejajar tepat dengan kolom Jumlah di atasnya (desktop, tablet, HP).
- Pilihan radio berbentuk kartu (cara bayar dll.): titik radio di tengah vertikal kartu, satu komponen yang sama di semua halaman.

- Pensil edit di baris daftar: di HP dan tablet ada di kanan atas, sejajar judul baris; di desktop tetap di tengah baris. Semua ukuran berjarak 17px dari tepi kanan kartu. Ikon unduh tidak ikut (tetap di posisi biasa).
- Baris PIC (dengan pensil) di HP dan tablet: baris info boleh memanjang sampai bawah pensil (nomor satu baris), nama diberi jarak kanan agar tidak menabrak pensil, jarak nama ke baris info 6px.
- Kartu Kategori (Produk & Harga): header standar (judul + deskripsi satu baris "Pengelompokan produk per lini.", tombol "+ Tambah" kanan atas). Per lini: judul memakai gaya label form (.wz-label: 13px, tebal 600, ink) dengan jarak 6px ke kotak, lalu satu kotak berisi baris kategori dengan garis pemisah. Baris = link penuh ke ubah kategori (tinggi 48px): nama, pil "n produk", panah kanan. Tanpa ikon pensil, tanpa label "x kategori".
- Desktop: baris daftar yang ujungnya hanya satu badge status (mis. Terverifikasi, Lunas, Selesai, label notifikasi) menaruh badge di tengah kanan baris, tidak turun ke bawah. Baris harga + badge tetap di kanan bawah. HP/tablet tetap.
- Filter desktop/tablet: pakai tab selama muat (batas dihitung dari lebar tab sebenarnya); dropdown hanya bila tidak muat (mis. Kontrak, 6 tab). Tab di baris bersama tombol/pencarian mengisi ruang sisa. HP selalu dropdown.
- Rp di dalam item notifikasi tidak tebal dan warnanya mengikuti teks sekitarnya.
- Jangan ada judul dobel: judul kartu yang sama dengan judul halaman (beserta subjudulnya) dihapus; tombol aksi di header kartu tetap.
- Jl. Gading Kirana Tim. = Registered Office (bukan Branch).
- Antrean Email (Pengaturan → Email) hanya menampilkan email yang belum terkirim: kolom Masuk Antrean/Kepada/Subjek/Akun, pencarian, Per Halaman 25/50/100, pager. Terkirim keluar dari antrean; gagal setelah 5 percobaan dicatat di Log Audit ("Email Gagal Dikirim" + penerima, subjek, akun, jumlah percobaan, alasan). Terkirim tidak dicatat di Log Audit.
- Zona Tangguhkan Pelanggan (kartu Kontak & Akun): teks keterangan selalu rata kiri; tombol di tengah (desktop & HP), di kanan sejajar nilai di atasnya (tablet).
- Margin Proyek (HPP): persen margin tampil sebagai pil hijau (badge success) di samping nominal margin, satu baris, tanpa titik pemisah. Persen = margin / pendapatan, dibulatkan.
- Akun email sistem disebut "Sistem" di UI (bukan "no-reply"); alamatnya no-reply@wise.net.id (dari env SMTP_*).
- Log Audit: kolom Waktu, Pelaku, Aksi (chip), Target ringkas "Jenis, kode/ID" (mis. Email, 4be1c2d7, Faktur, INV-…), Detail. Semua kolom kecuali Detail bisa di-sort. "Detail" membuka dropdown di bawah baris (data mentah JSON, mulai dari kolom Target); di HP menyatu di dalam kartu baris. Tidak ada halaman detail terpisah.

## S&K Penawaran, kategori, invoice & Pengaturan (keputusan 18 Des 2026 malam)
- Isi S&K final: docs/SK_PENAWARAN.md. Disimpan di DB per **lini → template** (Cloud: General, Network: General/Transit/KSO, Managed: General); tiap lini bisa tambah template (mis. Custom).
- Template S&K menempel di **kategori** (bukan produk). Kategori: Cloud = Colocation, Dedicated Server, Network = Bandwidth Internet & Fiber Optic (General), IP Transit (Transit), KSO (KSO), Managed = Remote Hands, Pengadaan Perangkat (General). Pilihan template di form kategori difilter per lini.
- Tambah/ubah kategori, lihat label Template S&K, dan ubah isi S&K: hanya **C-level & Direktur**. Template yang masih dipakai kategori tidak bisa dihapus (pindahkan kategorinya dulu).
- Editor S&K (Pengaturan → S&K Penawaran): grup per lini, Nama Template, poin = textarea, urutan dengan **drag & drop** (pegangan ⋮⋮, juga bisa keyboard), hapus poin, Tambah Poin. Perubahan hanya untuk penawaran baru; penawaran terbit menyimpan salinan S&K versi saat dibuat; perubahan masuk Log Audit.
- **Satu penawaran = satu template S&K** (tidak digabung). Produk dari kategori dengan template berbeda → penawaran dipisah. KSO selalu penawaran sendiri. S&K boleh lanjut ke halaman 2/3, TTD di halaman terakhir.
- Penawaran KSO: total tanpa baris DPP/PPN (sudah, 22 Des 2026: `ops::kso_totals` menyimpan vat 0 / total = subtotal bila `billing_pdf::is_kso_quote`; PDF & detail menyembunyikan DPP/PPN; `ops::one_terms_template` menolak penawaran yang mencampur produk dari kategori dengan template S&K berbeda).
- **Invoice digabung** per pelanggan per periode untuk Wise Cloud + Wise Network (General/Transit); jatuh tempo = **tercepat** dari layanan yang digabung; kop logo Wise dengan tagline ("Leading the Future"); tiap baris item punya keterangan "Lini, SVC-…". KSO: invoice & billing terpisah total (setoran omzet di billing lain). Wise Managed: invoice sendiri.
- **Menu Pengaturan hanya untuk Administrator/Direktur** (keputusan 22 Des 2026: C-level TIDAK bisa membuka Pengaturan); C-level mengubah S&K lewat menu S&K Penawaran (`/backend/quote-terms`). Role lain tidak melihat menu dan ditolak bila membuka URL.
- Pengaturan → Pembayaran (ikut portal lama): Rekening Enterprise (dengan faktur pajak, maks 2) & Personal Direktur (tanpa faktur pajak, maks 4), satu rekening per baris - nomor asli TIDAK pernah masuk kode/desain; Jatuh Tempo (hari): Cloud 7, Network 14, KSO 14, Managed 14 (default bila SOF tidak menentukan); invoice gabungan = tercepat (tanpa input).
- Kode produk (SKU) maks 5 karakter (huruf besar + angka, unik). Nomor layanan (SVC-26-00001) bukan SKU, tidak dibatasi.
- Belum: template dokumen SPK (alur kerja, dipakai Wise Managed & KSO) - isi perlu disepakati.

## Keputusan 21 Des 2026 (menggantikan bagian lama bila bertentangan)

### Alur dokumen final
- **Wise Cloud**: SPH → SOF + MSA → SAC → tagihan mulai dari SAC (tanpa uji coba).
- **Wise Network** (Dedicated/Transit): SPH → SOF → faktur biaya instalasi (dibayar di muka, tidak dikembalikan) → SPK → SAC → uji coba 7 hari → SHC → tagihan & masa kontrak mulai dari SHC. MSA ditandatangani di depan bersama SOF.
- **Wise Managed** (tanpa MSA/PKS sama sekali):
  - Barang: SPH → Faktur → kirim → SHC (penerimaan barang).
  - Jasa sekali bayar (mis. instalasi & konfigurasi): SPH → Faktur → SPK → pekerjaan selesai → SHC. Tanpa SOF/FAB.
  - Jasa berlangganan (pengelolaan bulanan): SPH → SOF → Faktur → SPK → tagihan rutin bulanan.
    Tagihan pertama = prorata bulan sebelumnya + bulan berjalan; tagihan berikutnya = bulan berjalan saja. Prabayar, tanpa masa kontrak; berhenti dengan pemberitahuan 30 hari.
  - Level layanan (nama sementara Easy/Middle/Hard) menurut jumlah & kompleksitas perangkat, contoh Middle = maks. 10 perangkat; tidak bisa turun level selama lingkup & perusahaan sama; perangkat wajib milik perusahaan pelanggan.
  - Pengiriman barang di luar Jabodetabek dan Jawa Barat wajib lunas di muka. Area pengiriman ditulis di info penawaran.
- Jatuh tempo default: Cloud 7 hari, Network 14 hari, Managed 21 hari.
- Bea meterai (SOP internal): dokumen dengan total ≥ Rp10 juta termasuk PPN.

### Penomoran dan nama dokumen (UI bahasa Indonesia)
- **Nomor dokumen tidak boleh diubah formatnya.** SPK tetap `WO/ATT/…` (judul cetak "SURAT PERINTAH KERJA"); PO tetap `PO/ATT/…`.
- Nama di UI/cetak: Penawaran Harga (QUO), Formulir Berlangganan (SOF), Faktur Tagihan / Faktur Tagihan Uang Muka Barang (INV),
  Surat Perintah Kerja (WO), Berita Acara Aktivasi (SAC), Berita Acara Serah Terima (SHC), Perjanjian Kerja Sama (MSA),
  **Pesanan Pembelian** (PO, sebelumnya "Purchase Order" - istilah lama tidak dipakai lagi di UI, menu, email, maupun cetak).

### Formulir Berlangganan (SOF)
- Informasi Penanggung Jawab: tanpa Jenis Kelamin. Informasi Perusahaan: Alamat, NIB, Akta Pendirian (No, tanggal, notaris),
  Akta Perubahan Terakhir (No, tanggal, notaris), SK Kemenkumham (No, tanggal).
- Kelengkapan dokumen Cloud/Network: KTP, NPWP, Akta Pendirian, Akta Perubahan Terakhir, SK Kemenkumham, NIB.
  Managed: KTP, NPWP, NIB (opsional), Surat Pesanan/PO pelanggan (opsional) - diunggah lewat sistem.
- SOF Network: Informasi Teknis (jenis layanan, routing, kapasitas & rasio, media, IP P2P, IP publik, VLAN, mode port, antarmuka RJ45/SFP),
  Kelengkapan Teknis (mode IP, jumbo frame, MTU, IPv6, Reverse DNS/PTR maks 5 baris), Titik Terminasi (Sisi A POP/jalur, Sisi B lokasi pelanggan, kontak & jadwal akses).
  Transit: tambah data BGP dan Titik Interkoneksi. Pernyataan pelanggan tidak mengulang isi S&K.
- SOF Managed (3 halaman, khusus jasa berlangganan, tanpa MSA): simulasi tagihan pertama/kedua, Rincian Layanan (level & kuota perangkat; detail perangkat diisi staf saat input produk),
  bagian 9 "Ketentuan Layanan" (4 poin: level/kuota & tidak bisa turun level; perangkat milik pelanggan; di luar lingkup ditagih terpisah; tanpa kontrak, berhenti 30 hari).

### Verifikasi pelanggan (2 level)
- **Verifikasi Dasar**: KTP penanggung jawab + NPWP perusahaan. Cukup untuk memesan Wise Managed.
- **Verifikasi Lanjutan**: Akta Pendirian (no, tanggal, notaris, file), Akta Perubahan Terakhir (no, tanggal, notaris, file; ada pilihan "Tidak ada akta perubahan"),
  SK Kemenkumham (no, tanggal, file), NIB (nomor, file). Wajib untuk memesan Wise Cloud dan Wise Network; bisa dilengkapi nanti dari Profil Perusahaan.
- Wizard registrasi 6 langkah; "Situs Web" wajib. Badge level di daftar Pelanggan ("Dasar"/"Lanjutan"), tab "Verifikasi Lanjutan" untuk antrean review staf.
- Skema DB: migrasi `0026_verifikasi_po_barang_jasa.sql`.

### S&K penawaran
- Isi final di `docs/SK_PENAWARAN.md` (diperbarui 21 Des 2026): "biaya registrasi" → **biaya instalasi** di semua lini; penutup Cloud/Network/Transit mengacu SOF + MSA;
  Network: pengurangan kapasitas hanya setelah kontrak minimal (kecuali kembali ke kapasitas awal), pindah lokasi = instalasi baru; Managed 13 poin tanpa MSA.

### Pesanan Pembelian (PO ke vendor)
- Judul cetak "PURCHASE ORDER", nomor `PO/ATT/…`, kop email procurement@artawise.com.
- Kepada (urut): nama PIC, nama PT (tebal), alamat, no HP, email. Kanan: Lini Layanan, lalu NPWP kita. Salam "Dengan hormat, Bapak/Ibu,".
- Jenis item PO hanya **Barang** dan **Jasa berlangganan** (tidak ada jasa sekali bayar di PO). Biaya awal jasa (mis. Biaya Registrasi) = jasa berlangganan, "dibayar sekali di awal".
- Tabel: No, Deskripsi (baris keterangan: Barang / Jasa berlangganan (bulanan) / Jasa berlangganan, dibayar sekali di awal), Jml, Harga Satuan, Jumlah, lalu Subtotal, DPP, PPN, Total, Terbilang.
- **Satuan Jumlah**: barang = pcs; local loop / IP transit = kapasitas (Mbps/Gbps); colocation = U.
- Ketentuan (urut): Referensi ("Mohon cantumkan nomor PO ini pada penawaran dan faktur tagihan Anda"), Lokasi Pengiriman (PO barang) atau Lokasi Instalasi (PO jasa), Masa Berlangganan (khusus jasa berlangganan), Pembayaran (khusus PO barang), Penagihan, Konfirmasi (PO ditandatangani balik dalam 3 hari kerja), Pembatalan (PO barang: pengiriman melewati tanggal yang disepakati; PO jasa: instalasi melewati tanggal yang disepakati).
- Pembayaran: hanya dicetak di PO barang (isian Pembayaran di form juga hanya muncul untuk vendor barang). PO jasa mengikuti kalimat Penagihan (tanggal 25), supaya tidak ada dua tenggat.
- Tanggal Diperlukan hanya dicetak di kanan atas, tidak diulang di Syarat & Ketentuan.
- Kalimat pembuka: "Dengan ini kami memesan barang berikut …" (PO barang) atau "… layanan berikut …" (PO jasa).
- Tabel PO tanpa kolom Disc (PO tidak punya diskon).
- Penagihan: jasa berlangganan → faktur di awal bulan berjalan, tenggat bayar sampai tanggal 25 bulan berjalan; barang → faktur setelah barang diterima.
  Faktur tagihan beserta Faktur Pajak dikirim ke **finance@artawise.com**. Tidak ada kontak NOC di PO.
- TTD: kiri "Hormat kami," (PT Arta Teletama Teknologi), kanan "Disetujui oleh," (vendor).
- Form PO Baru: Tanggal Diperlukan + Lokasi Pengiriman (vendor barang) atau Lokasi Instalasi (vendor jasa); item punya jenis (barang / jasa berlangganan; biaya awal = jasa tidak bulanan) dan satuan.

### Email (template)
- Semua email memakai **logo Wise Zone** (bukan logo per lini); lini layanan tampil sebagai label kecil di kanan atas kartu (email sistem tanpa label).
- Footer email: alamat 3 kolom seperti footer dokumen cetak (Head Office | Registered Office | NOC, dipisah garis tegak), lalu baris tengah nama PT, website, telepon + keterangan pengirim.
- Email PO = "Pesanan Pembelian" dari procurement@, catatan: cantumkan nomor PO, PO ditandatangani balik 3 hari kerja, faktur + Faktur Pajak ke finance@.

### UI
- Tab filter di tablet: jika tab tidak muat di baris toolbar (mis. Pelanggan, 5 tab), berubah jadi dropdown seperti HP.


## Status build baru (sesuai kanvas) - diperbarui 21 Des 2026 malam
Keputusan user: bikin ulang semua halaman persis seperti kanvas, bertahap per grup, setiap tahap di-push ke `main` (user setuju merge ke main per tahap).
- **Sistem desain**: `web/src/lib/wz/wz.css` (= `static/wz.css`) dibuat dari CSS kanvas (`combined.css` + CSS kerangka/komponen) dengan `web/tools/devcss.py`
  (kelas `.dev-d/.dev-t/.dev-m` kanvas → media query ≥1024 / 768–1023 / ≤767). Jika kanvas berubah, generate ulang file ini, jangan edit manual.
  Penyesuaian aplikasi: `web/src/lib/wz/app-shell.css` (Svelte) dan `static/wz-auth.css` + `static/wz-auth.js` (template auth). CSP melarang script inline → semua JS di file statis.
- **Tahap 1 (selesai)**: kerangka `/app` (Svelte) memakai markup kanvas `wz-root has-shell sb` → `wz-side` / `wz-col` > `wz-head` + `wz-main` / `wz-bottombar`.
  Menu staf & klien dari `nav_for` (src/routes/api_v1.rs), sama dengan `templates/layout.html`. Pelanggan (`/app/users?tab=customers`) dan Akun Staf (`?tab=staff`) halaman terpisah.
- **Tahap 2 (selesai)**: template auth (login, lupa/reset, 2FA, registrasi, selesai, undangan tidak valid) memakai markup kanvas `.auth`. Wizard registrasi 6 langkah;
  Verifikasi Dasar (KTP_DIRECTOR + NPWP) wajib, Lanjutan opsional (AKTA + no/tgl/notaris, AKTA_PERUBAHAN atau `no_akta_perubahan`, SK no/tgl, NIB). Kolom baru di migrasi 0027.
- **Selesai juga (21 Des malam)**: Pelanggan (saringan verifikasi + badge Dasar/Lanjutan + detail akta/SK/PIC), Pesanan Pembelian (jenis item, satuan, Tanggal Diperlukan,
  Lokasi, Masa Berlangganan, PDF "PESANAN PEMBELIAN" + ketentuan baru, email vendor), email HTML berdesain kanvas (`mail::html_email`), aturan pesanan Cloud/Network wajib
  Verifikasi Lanjutan untuk pelanggan baru (migrasi 0028, pelanggan sebelum 22 Des 2026 dikecualikan), portal pelanggan "Lengkapi Verifikasi Lanjutan" (`POST /user/verification`).
- **PDF**: judul Indonesia (PENAWARAN HARGA, FAKTUR TAGIHAN, KUITANSI, PESANAN PEMBELIAN); Penawaran memakai S&K final per lini dari docs/SK_PENAWARAN.md (`billing_pdf::sk_points`; template Transit/KSO dipilih dari nama item). Editor S&K tahap 1 sudah ada: Pengaturan → S&K Penawaran, satu textarea per template (Cloud, Network General/Transit/KSO, Managed), satu poin per baris, tombol Kembalikan bawaan; tabel `quote_terms` (migrasi 0031), salinan `billing_documents.terms_snapshot` disimpan saat penawaran disetujui, perubahan masuk Log Audit. Tahap 2 (sudah): editor per poin dengan urutan seret (field `point` berulang, `axum_extra::Form`), daftar template di kiri seperti kanvas; template kategori (Transit/KSO, bisa diubah lewat ikon pensil di daftar kategori, `POST /backend/categories/{id}`) dipakai lebih dulu lewat `billing_pdf::sk_key_for` (cocokkan nama item dengan nama produk katalog), lalu nama item. Tahap 3 (sudah, migrasi 0037): template tambahan per lini (`quote_term_templates`, "Tambah Template" menyalin S&K General lini itu; nama bisa diubah; tidak bisa dihapus selama dipakai kategori), kategori bisa diikat ke template tambahan (`product_categories.sk_template_id`, prioritas tertinggi di `sk_key_for`), Pratinjau Penawaran (`POST /backend/quote-terms/preview`, PDF contoh dengan poin yang sedang diedit), akses editor & ubah kategori = C Level/Administrator/Direktur (`quote_terms::can_edit`; C Level memakai halaman `/backend/quote-terms` + menu "S&K Penawaran", Administrator lewat tab Pengaturan). Modul: `src/routes/quote_terms.rs`, partial `templates/staff/_quote_terms.html`. PDF Formulir Berlangganan memuat data penanggung jawab + akta/SK.
- **Wise Managed (kode)**: SPK selesai → langsung Berita Acara Serah Terima (tanpa BAA; termin milestone "BAA" ditagih saat SPK selesai); penawaran dengan baris bulanan (MRC)
  → Formulir Berlangganan dulu, tanpa baris bulanan → langsung BA proyek (catatan termin pembayaran internal) → faktur → SPK/BAST; tanpa PKS/MSA. Tagihan bulanan pertama di tanggal 1
  sudah berisi prorata bulan sebelumnya + bulan berjalan (`jobs::periods_until`). Cara bayar barang dipilih saat penawaran disetujui: FULL (lunas di awal) atau DP70 (70% di awal + 30% saat dikirim kurir kami, ditagih saat BAST) - DP70 hanya bisa dipilih jika staf mencentang "dikirim kurir kami ke Jabodetabek/Jawa Barat" di penawaran (`dp70_allowed`, migrasi 0030); termin 50-30-20 khusus proyek instalasi (ada baris jasa): 50% saat disetujui, 30% saat SPK selesai, 20% saat BAST sah (`billing_documents.payment_terms`, migrasi 0029); BA proyek Managed dibuat otomatis berstatus SIGNED (`data.auto = 1`) hanya sebagai catatan termin internal, faktur termin langsung dibuat; barang saja → langsung BAST.
- **PDF dokumen layanan (selesai 21 Des malam)**: `render_form` (billing_pdf.rs) mendukung blok Kepada + fakta kanan, paragraf pembuka, tabel bebas (`FormTable`), checklist, jam mulai/selesai, pasal (MSA), kalimat penutup, kotak paraf di footer tanpa ornamen, "Halaman X dari Y", TTD garis + "Nama, Jabatan".
  SPK (`spk::pdf`): Kepada + Lini/Jadwal, Referensi/Teknisi/Lokasi/Titik Koordinat/PIC/Instruksi, tabel Perangkat/Material + SN, checklist, jam, TTD Teknisi | PIC Lokasi; isian baru saat terbitkan SPK: Titik Koordinat, Perangkat/Material ("Nama | Jml | SN" per baris), Checklist (migrasi 0032).
  Berita Acara Aktivasi: Lini + Uji Coba, spesifikasi (Bandwidth, IP Publik, VLAN, perangkat SN) + tabel hasil tes (isian opsional di form BAA) + lampiran = berkas laporan SPK; Pihak Pertama | Pihak Kedua.
  Berita Acara Serah Terima: layanan (Tagihan Bulanan Mulai) atau Managed barang & pekerjaan (tabel barang "Nama | Jml | SN | Garansi", pekerjaan "Pekerjaan | Hasil"); BAST otomatis → "Disahkan otomatis … masa uji coba berakhir tanpa keluhan".
  Perjanjian Kerja Sama: 12 pasal naskah kanvas (wajib direview legal), masa berlaku, paraf di tiap halaman, meterai Pihak Kedua. Email kop dokumen layanan = Email Legal (Pengaturan, baru).
- **BAST otomatis (selesai)**: `docs::run_auto_bast` di penjadwal internal: Wise Network, BAA sah + `trial_until` lewat, tanpa tiket terbuka sejak aktivasi (tiket ditutup → +3 hari) → BAST SIGNED `signed_via = 'AUTO'` (migrasi 0033), tagihan bulanan & MSA lanjut seperti BAST manual. Pelanggan mendapat notifikasi (dan email notifikasi) "Berita acara serah terima disahkan otomatis".
- **Template server ke markup kanvas (mulai 21 Des malam)**: `static/wz-page.css` = sistem desain kanvas di-scope ke `.wz-page` (dibuat `web/tools/scopecss.py` dari `static/wz.css` + CSS lokal semua board kanvas + `web/tools/wz-compat.css`; jangan edit manual, jalankan ulang skrip). Halaman yang sudah dikonversi dibungkus `<div class="wz-page stack">` dan memakai komponen `templates/wz.html` (`tabs`, `tabsx` (container query), `card_head`, `doc_status`, `pager`, `per_page`, `empty`); ikon kanvas `wi("nama")`; select `.wz-input` tidak diganti widget lama (app.js); `select[data-nav]` = saring/per halaman via tautan; filter `truncate`.
  Sudah (markup kanvas): staf - Ringkasan, Tagihan (pager + Per Halaman), Prospek & SPH, Pesanan, Produk & Harga + Ubah Produk (`/backend/products/{id}`, deskripsi, Publik/Privat, template S&K per kategori, migrasi 0035), SPK, Layanan Aktif, Dokumen Layanan, Kontrak/Dokumen Lain, Pengadaan, Vendor, Tiket, Monitor, Pengumuman, Log Audit (tab Semua/Tagihan/Tiket/Pengguna + Ekspor CSV `/backend/audit-logs/export.csv`);
  pelanggan - Ringkasan, Pesan Layanan (Katalog/Permintaan Layanan), Tagihan, Kontrak, Tiket, Status Jaringan, Pengumuman.
  Juga sudah: Detail Pelanggan, Detail Prospek, Detail Layanan, Detail SPK (material/checklist/koordinat), Detail Tiket, Notifikasi, Tiket Baru, Akun, Pengaturan Monitor, tampilan kontrak.
  Juga sudah (22 Des): Detail SPH/Faktur (kertas dokumen + Aksi + Riwayat timeline + Lampiran + Dokumen Layanan), Detail Dokumen Layanan, Dokumen Baru/Ubah, PO Baru/Detail PO, Pengaturan, Laporan Pendapatan/Biaya - lalu disusun ulang mengikuti kanvas (Pengaturan Perusahaan/Pembayaran: grid `set-g` + kotak kantor `of-g` + bar simpan; Laporan: `rp-top`/`rp-dates` + `wz-stats`; Detail PO & Dokumen Layanan: `gmain` 2 kolom; Dokumen Baru/PO Baru: seksi bernomor `wz-sec`). Awalnya dikonversi semi-otomatis (`/tmp`-skrip: kelas lama → wz) dan memakai aturan kompatibilitas di `web/tools/wz-compat.css` (`.field`, input polos, `.kv > span`, `.tabs[data-panels]`, `.row-item`, `.form-row`, `.save-bar` di dalam `.wz-page`). Semua halaman server kini di dalam `.wz-page`; `static/wz-bridge.css` tinggal untuk sisa markup lama.
  Pengembangan: `DEV_ASSETS_DIR=<repo>` memuat templates/ dan static/ dari disk tanpa build ulang (i18n tetap perlu build).
- **Service Inquiry (selesai)**: tabel `service_inquiries` (migrasi 0034); pelanggan terverifikasi kirim lini/kebutuhan/lokasi/target/lampiran (`POST /user/inquiries`) → notifikasi + email ke sales (divisi SALES, Administrator, C Level); staf: Tolak (`/backend/inquiries/{id}/reject`, pelanggan diberi tahu) atau Buat SPH (`/backend/billing/new?customer=…&inquiry=…`, saat SPH dibuat inquiry jadi QUOTED + notifikasi pelanggan).
- **Berikutnya (sisa)**: 3 Penjualan (Prospek & SPH, Pesanan + Permintaan, Produk & Harga + kategori), 4 Pelanggan (tab Terverifikasi/Verifikasi Lanjutan/Menunggu/Ditangguhkan/Semua,
  badge Dasar/Lanjutan dari `customer_verification_level`, detail pelanggan + review dokumen), 5 Layanan (SPK, Layanan Aktif, Dokumen), 6 Keuangan (Tagihan, Pesanan Pembelian:
  form PO Baru dengan jenis item barang/jasa berlangganan + satuan + Tanggal Diperlukan + Lokasi, Laporan), 7 Operasional & Sistem (Tiket, Monitor, Pengumuman, Akun Staf, Log Audit,
  Pengaturan), 8 Portal pelanggan (termasuk Akun, Verifikasi Lanjutan dari Profil Perusahaan), 9 PDF dokumen cetak & email (logo Wise Zone, footer 3 kolom).
- Cara tes lokal: Postgres 16 di /tmp/pgt (port 55432), `CAPTCHA_DISABLED=true`, superuser `create-superuser`, login via POST `/auth` dengan header `Origin`.

## Status build baru (22 Des 2026, lanjutan)
- Portal pelanggan: `GET /user/services` (Layanan Saya, tab per lini, badge Uji Coba dari `trial_until` BAA) dan `GET /user/services/{id}` (rincian, Dokumen, Faktur Terakhir lewat `billing_items.service_id`, Bantuan → `/user/tickets/new?service=`). `GET /user/verification` halaman Verifikasi Lanjutan tersendiri (status per dokumen, terkunci saat diperiksa); kartu Level Verifikasi di Ringkasan menautkannya.
- Detail Dokumen Layanan & Detail PO: dua kolom kanvas (Riwayat/Langkah, Jadwal & Pembayaran, File, Tindak Lanjut di kanan).
- Pengaturan: telepon satu isian per nomor (`phone1..phone4`, digabung " / "), tab Email (kartu mailbox `mb`) dan S&K sesuai kanvas.
- CSS: `.wz-page.stack` sekarang flex (sebelumnya jarak antar kartu hilang); kartu grafik ringkasan diberi tinggi minimum.
- Uji coba (22 Des): `docs::trials` (BAST belum sah + BAA sah dengan `trial_until`; ditahan bila ada tiket terbuka, +3 hari setelah tiket ditutup) dipakai kartu "Layanan dalam Uji Coba" di Ringkasan pelanggan (Laporkan Kendala, Setujui SHC → `POST /user/handover/{id}/approve`, tagihan mulai hari itu) dan kartu Status Detail Layanan staf (banner ditahan).
- Aksi berat: `data-confirm-code` (+ `data-confirm-title`, `data-confirm-yes`) di form → dialog wajib ketik kode, nilai dikirim sebagai `confirm` dan dicek server (Hentikan Layanan = kode SVC, Hapus Monitor = nama monitor, Batalkan SPH = 4 digit terakhir nomor). Toast Urungkan: `flash::redirect_ok_undo(to, msg, "/backend/…?field=value")` (tangguhkan layanan/pelanggan, nonaktifkan staf, tarik pengumuman); toast kanan bawah (desktop) / di atas bottom bar.
- Halaman sistem: `render::system_page` (layout auth kanvas) untuk 404, 403 (`AppError::ForbiddenLevel`, level dari `auth::min_level`), Sesi Berakhir (`/session-expired`, cookie sesi kedaluwarsa pada GET), Sedang Pemeliharaan (env `MAINTENANCE_UNTIL`="03:00 WIB" + opsional `MAINTENANCE_NOTE`; /static, /healthz, /api/public tetap jalan).
- Titik koordinat SOF: pelanggan memasang pin di peta (Leaflet lokal `static/vendor/leaflet`, ubin OpenStreetMap - CSP img-src mengizinkan tile.openstreetmap.org, Permissions-Policy geolocation=(self)) atau "Lokasi Saya"; disimpan `data.site_coords`, ikut ke BA/BAA/BAST, PDF SOF, prefill SPK, tautan "Buka di Maps".
- Uji alur penuh lokal (22 Des): prospek → SPH → kirim → terima lewat tautan → undangan → registrasi → verifikasi → SOF (koordinat) → BA → faktur termin 1 → SPK (teknisi, foto, laporan) → SAC → uji coba (tiket menahan, +3 hari) → SHC otomatis → termin 3 → MSA → faktur bulanan pertama (prorata 21–31 Des + Jan); Cloud: SPH → SOF → faktur OTC → SAC (layanan aktif, tagihan mulai dari tanggal SAC) → MSA (`after_signed` FAB/BAA untuk CLOUD; jalur lama `ensure_cloud_order` tidak dipakai lagi); Managed barang (FULL → BAST) dan proyek (STAGED 50%). Perbaikan dari uji: tanggal PDF dokumen layanan memakai zona WIB, jam mulai/selesai SPK terisi dari catatan teknisi, label "Akta Perubahan" di SOF, halaman Penawaran Terkirim/Undangan Siap/Kode Pemulihan ke markup kanvas.
- SHC bisa manual atau otomatis (22 Des 2026): pelanggan "Setujui SHC" kapan saja selama uji coba (tidak ada tiket terbuka); jika lupa, SHC disahkan otomatis setelah uji coba (PDF Pihak Pertama: "Sistem Wise Zone, disahkan otomatis").


## Dokumen cetak mengikuti kanvas (22 Des 2026)

- Semua PDF: kop, judul navy 13.5pt, "No. …", "Tanggal …, Halaman X dari Y" di tiap halaman; margin 18/191 mm; header tabel navy; bahasa lihat bagian Bahasa.
- QUO/INV/PAID: `billing_pdf::render` + `bill_extra` (SKU & deskripsi dari katalog, Kepada, label kanan navy, Terbilang, S&K/ketentuan pembayaran, tanda tangan).
- SPK/SAC/SHC/MSA/PO: `render_form` (daftar label–nilai satu kolom tanpa judul bagian, Jam Mulai/Selesai sebagai baris, SHC otomatis kotak hijau putus-putus).
- Formulir Berlangganan: `docs::sof_content` → `FormDoc.summary` + `FormDoc.blocks` (`SofBlock`: Bar, Kv, Wide, Sub, Sub2, Checks, Fees, Boxes, Steps, Note, Numbered, PageBreak), pembagian halaman seperti kanvas per varian (`docs::fab_variant`: CLOUD, NETWORK, TRANSIT, MANAGED). Pernyataan Pelanggan = `terms`, tanda tangan Pihak Pertama | kotak meterai di tengah | Pihak Kedua.
- Isian baru di data SOF (Network): kelengkapan teknis pelanggan (`tech_ip_mode`, `tech_jumbo`, `tech_mtu` 576–9216, `tech_ipv6`, `tech_rdns` ≤5), Transit (`bgp_*`), titik terminasi pelanggan (`site_name`, `site_building`, `site_device`, `site_backup`, `site_bm`, `site_hours`, `site_rules`); "Dari Kami" hanya staf (`tech_type`, `tech_routing`, `tech_capacity`, `tech_media`, `tech_p2p`, `tech_public`, `tech_vlan`, `tech_port`, `tech_iface`, `term_pop`, `term_path`, `term_ix`, `term_port`; kosong → "Dicantumkan di SAC"). Form: `templates/_fab_tech.html`.
- Kontak pelanggan Administrasi & Legal (opsional, migrasi 0038 `contact_type` ADMIN/LEGAL), diisi di dashboard pelanggan; tampil di bagian Kontak Pelanggan SOF.

## Email sesuai kanvas e-* (22 Des 2026)

- Isi email ditulis dengan markup baris (`mail::html_email_with` / `mail::plain_text`): `@@ Lini` lencana, `# Judul`, `| Label: Nilai` kotak ringkasan, `[[Tombol]] url`, `~ catatan`; lampiran tampil sebagai chip PDF sebelum tombol.
- Penawaran (e-quo), aktivasi akun (e-invite), atur kata sandi (e-reset), pesanan pembelian (e-po), permintaan layanan (e-inquiry), notifikasi (e-due/e-ticket/e-bast: judul, ringkasan faktur bila tautan `/user/billing/{id}`, tombol Lihat Faktur/Tiket/Dokumen).
- Baru: faktur tagihan terbit (e-inv, mailbox Billing, PDF) saat INV disetujui, dan pembayaran diterima (e-paid, mailbox Finance, kuitansi) saat ditandai lunas - `routes/doc_mail.rs`. Notifikasi "New document" untuk QUO/INV tidak diemail ulang (migrasi 0039). e-tax (faktur pajak) belum: belum ada unggahan faktur pajak di sistem.
- Pesan dinamis diterjemahkan lewat kunci `{}` di i18n/id.json (`i18n::tr_pattern`). Istilah UI: "invoice" → "faktur tagihan"/"Faktur".
- Nama file unduhan memakai tanda hubung (`INV-ENT-ATT-26-12-0003.pdf`).

## Bahasa (keputusan 22 Des 2026, menggantikan catatan lama)

- UI portal (template lama dan Svelte) bawaan **bahasa Inggris** untuk semua: pengunjung yang belum login, akun baru, dan semua akun lama (migrasi 0040). Pengguna bebas pindah ke Bahasa Indonesia lewat pilihan bahasa (cookie / Akun Saya); pilihan itu tersimpan.
- Terjemahan Indonesia tetap lengkap di i18n/id.json (teks baru wajib ditambah di sana).
- PDF yang **diunduh** mengikuti bahasa akun **pengunduh** (keputusan 25 Des 2026). Lampiran email dan tautan publik mengikuti bahasa akun penerima (PO mengikuti bahasa dokumen vendor, prospek Indonesia). Perjanjian Kerja Sama (MSA) selalu dua bahasa berdampingan: kiri Inggris, kanan Indonesia.

## Keputusan 23–24 Des 2026 (menggantikan bagian lama bila bertentangan)

- **Setiap revisi di sistem, perbarui juga CLAUDE.md ini** dalam commit yang sama.
- **Revisi diberikan lewat sistem yang berjalan**: bila sistem berbeda dengan dokumen ini atau kanvas, sistem yang berlaku dan dokumen ini disesuaikan.

### Istilah dan teks
- **Huruf kapital keterangan**: di semua note/keterangan bahasa Indonesia hanya huruf pertama tiap kalimat yang kapital, sisanya kecil semua, termasuk nama dokumen, peran, dan halaman. Pengecualian: singkatan dan nama merek/perusahaan (NPWP, SAC, SHC, PDF, PT, Wise Cloud). Judul, menu, tab, tombol, dan label tidak berubah.
- **Tidak ada "berita acara" di teks** (note, keterangan): sebut SAC dan SHC. Nama resmi dokumen SAC/SHC tetap "Berita Acara Aktivasi" / "Berita Acara Serah Terima". BA lama sudah dihapus.
- Istilah: "Prospek & Penawaran", "buat penawaran" (bukan SPH), "Surat Perintah Kerja" (bukan SPK di menu), "Terdaftar" (Onboarded; bukan Converted), "Dibatalkan" (status prospek Lost ditampilkan Cancelled), "peran", "staf", "tim bantuan", "kotak email", "Administrator" (bukan superuser). "Network" tidak diterjemahkan. Menu Kontrak (bukan Kontrak Legal), status "Menunggu Tanda Tangan".
- Menu staf: Ringkasan; Penjualan (Prospek & Penawaran, Pesanan, Produk & Harga); Pelanggan; Layanan (Surat Perintah Kerja, Layanan Aktif, Dokumen Layanan); Keuangan (Tagihan, Pengadaan Vendor, Laporan); Operasional (Tiket Bantuan, Monitor Jaringan, Pengumuman); Sistem (Akun Staf, Log Audit, S&K Penawaran, Pengaturan).
- Tombol bertanda "+" tidak memakai kata "Tambah" (`+ Staf`, `+ Kategori`, `+ Nomor`). Tombol PO baru = `+ Pembelian`; tombol di Tagihan = `+ Tagihan`, halaman baru berjudul "Tagihan Baru".

### Alamat halaman
- Nama halaman dan tab di alamat berbahasa Inggris mengikuti label: `/backend/wo` (bukan spk), tab `?tab=onboarded|to-pay|awaiting-signature|…` (`web/src/lib/tabs.ts`). Tab "Semua" paling depan. Tab bertahan saat dimuat ulang.

### Navigasi dan tampilan
- Menu sidebar/HP tetap menyala di halaman turunan: detail pelanggan → Pelanggan; Dokumen Lain dan detail kontrak → Dokumen Layanan; S&K Penawaran (akun yang punya Pengaturan) → Pengaturan; detail dokumen di portal pelanggan → Kontrak (`menuPath()` di `+layout.svelte`).
- Tidak ada judul kartu di atas daftar; tab dan tombol utama satu baris. Semua tab "Semua" menampilkan angka, ukuran tab dan kolom cari seragam di semua halaman.
- Dokumen Lain = tab di samping Ditandatangani di Dokumen Layanan, dengan angka.
- Jarak rata **12px** di semua ukuran: tepi layar, sidebar ke isi, header ke kartu, antar kartu.
- Area yang bisa di-scroll: isi memudar di tepi, bayangan di bawah header dan di bar bawah (`web/src/lib/fade.ts`, `app-shell.css`). Header polos tanpa blur. Bayangan tidak dipakai di sidebar.
- Pindah menu/tab seketika tanpa kedip atau pudar bertumpuk; header, sidebar, bar bawah diam. Daftar tab lain disiapkan lebih dulu.
- Popup notifikasi/akun: atas sejajar kartu di belakangnya, tinggi ke bawah bebas; latar lebih gelap di mode gelap. Di HP/tablet header dan bar bawah tetap terang.
- Ubah nama di Akun: klik "Ubah" dulu baru bisa diisi; Simpan di bawah.
- Nama file panjang dipotong "…" satu baris.
- Pengaturan: bilah simpan statis di ujung isi (tidak mengambang), kecuali tab Email yang punya pola sendiri; S&K memakai bilah simpan selebar kartu; Email Legal ada di tab Perusahaan.
- Edit kategori (Produk & Harga): `Batal`/`Simpan` di kanan bawah. Produk punya tab lini layanan.
- Baris kategori: tombol edit (pensil) selalu paling kanan; hapus (hanya kategori tanpa produk) di kirinya.
- Log Audit: kolom Detail rata kiri; baris dibuka hanya ke bawah (posisi atas tidak bergeser).
- Monitor Jaringan: token Uptime Kuma diisi langsung di portal.
- Halaman masuk: latar aurora bergerak (hanya transform) dan judul bergradasi **diam** (animasi pada teks gradasi membuat judul berkedip di Safari). Tautan bahasa dan tombol Terang/Gelap di bawah form berukuran dan berwarna sama.

### Isian form

Pendaftaran memeriksa isi tiap kolom saat klik Lanjut, dan server memeriksa ulang (`util::field_problem` dan `static/wz-auth.js`, ubah keduanya sekaligus). Peringatan muncul sebagai toast merah di langkah tempat kolomnya berada, diawali nama kolom.

- Nama, notaris, tempat lahir, kota, provinsi: huruf saja, minimal 3 huruf.
- Nama perusahaan, grup, jenis usaha, jabatan: harus berisi huruf.
- Alamat: minimal 10 karakter, 2 kata.
- NIK: 16 digit, atau nomor paspor 6–9 karakter huruf dan angka. NPWP: 15 atau 16 digit. NIB: 13 digit.
- No. HP: diawali 8, 9–12 digit; nomor luar negeri diawali +. Kode pos: 5 digit. Website: http(s)://domain.
- Tanggal lahir: minimal 17 tahun. Tanggal akta dan SK: tidak boleh di masa depan.
- File: KTP/NPWP foto maks 2 MB; dokumen lain PDF maks 10 MB.

- Aturan yang sama berlaku di form dalam portal (`util::check_field`, pesan diawali nama kolom): kontak pelanggan, alamat pelanggan, nama staf dan profil, undangan, prospek, vendor, vendor di surat perintah kerja, kontak dan alamat instalasi di Formulir Berlangganan (saat diajukan), Verifikasi Lanjutan (notaris, NIB, tanggal; saat dikirim, bukan draf). Telepon kantor, prospek, dan vendor boleh nomor tetap.
- **Semua kolom isian** (sisi pelanggan dan admin) punya contoh dummy abu-abu (placeholder): `John Doe`, `PT Contoh Jaya`, `john.doe@example.com`, `812-0000-0000`, `Jl. Contoh No. 1, Jakarta Selatan`. Jangan pakai data asli. Contoh berupa kalimat mengikuti bahasa (`i18n/id.json`).
- No. akta: `01,-` (pendirian), `02,-` (perubahan).
- Dikecualikan: kata sandi, pilihan (dropdown), unggah file, kolom hanya-baca.
- Kolom tanggal/jam: isi di tengah kotak; di iPhone/iPad yang kosong menampilkan `dd / mm / yyyy` / `--:--`. Input tanggal baru wajib punya atribut `data-empty` saat kosong.

### Kartu sambutan (Ringkasan, `lib/wz/Hello.svelte`)
- Hanya di Ringkasan: inisial, sapaan diketik tiap halaman dibuka, nama + badge jabatan, latar aurora ikut tema.
- Sapaan: login pertama setelah registrasi "Selamat bergabung!"; login pertama lain "Selamat datang!"; berikutnya "Selamat datang kembali!"; pindah menu lalu kembali = salam sesuai jam. Refresh tetap sapaan login.
- Badge verifikasi: hijau untuk Verifikasi Lanjutan, kuning saat diperiksa, tanpa badge untuk Dasar.

### PDF
- Kop: logo atas 8,5 mm, tinggi 16,4 mm, tepi kiri 18 mm. Footer 3 kantor mulai ±21 mm dari bawah; ornamen pojok kanan bawah menjorok keluar halaman. Tidak ada baris "Dibuat oleh portal".
- Kantor default: Head Office, Registered Office, NOC (yang sudah disimpan di Pengaturan tetap dipakai).
- NPWP perusahaan dicetak di faktur tagihan enterprise, Formulir Berlangganan, dan Pesanan Pembelian (kanan atas, di bawah Lini Layanan).
- Kolom SKU melebar mengikuti SKU terpanjang; cap LUNAS tidak boleh menimpa catatan.

### Belum dicocokkan dengan kanvas
- PDF Formulir Berlangganan Managed, halaman 2 dan seterusnya, serta varian penawaran KSO/prospek.

## Keputusan 24 Des 2026 (menggantikan bagian lama bila bertentangan)

### Cek coverage (Wise Network)
- Penawaran Wise Network hanya bisa dibuat untuk lokasi yang sudah dicek dan tercover, termasuk pelanggan lama yang minta lokasi baru atau pindah. Perubahan layanan berjalan dikecualikan.
- Diisi sales saja, di Detail Prospek dan Detail Pelanggan: alamat, titik peta, layanan, kapasitas, hasil, POP/jalur, media, waktu pasang, catatan.
- Hasil: Tercover / Tercover dengan biaya tambahan / Tidak tercover (alasan wajib). Biaya tambahan harus masuk biaya instalasi di penawaran.

### Penawaran
- Semua penawaran berlaku 14 hari sejak terbit, ditulis di poin pertama S&K.

### Cara bayar
| Jenis | Cara bayar |
|---|---|
| Managed jasa sekali bayar | lunas |
| Managed barang saja | lunas, atau DP 70% + 30% saat dikirim (hanya kurir kami, Jabodetabek dan Jawa Barat) |
| Managed jasa bulanan | bulanan, jatuh tempo 21 hari |
| Managed proyek (tanpa biaya bulanan, ada jasa, total > Rp 50 jt termasuk PPN) | lunas, atau 50/30/20 |
| Network General | lunas, atau 70, 30 (30% setelah SHC) |
| Network Partnership | lunas, atau 50/30/20 |

### Alur
- Proyek Managed: Penawaran → SOF → faktur 50% → MSA → SPK → faktur 30% → SHC → faktur 20%. SPK tidak bisa terbit sebelum MSA ditandatangani. Hanya proyek yang memakai MSA.
- Network General dan Transit: Penawaran → SOF + MSA → faktur instalasi → WO → SAC → uji coba 7 hari → SHC → tagihan mulai.
- Partnership (dulu KSO, survei lebih dulu): Penawaran → SOF → faktur instalasi (50%) → SPK internal (30%) → SAC (20%) → SPK Internet Partnership → tagihan bulanan mulai. Tanpa uji coba, tanpa SHC.
- SPK Internet Partnership (`SPKM-...`): Agen bekerja sebagai agen kita. Isi: area Partnership, fee Agen, masa kontrak, tanggal mulai; disetujui Administrator. Teks pasalnya masih draf, perlu ditinjau legal.

### Vendor dan PO
- Vendor punya jenis Barang atau Jasa (daftar terpisah). Satu PO hanya barang atau hanya jasa, mengikuti jenis vendor. Daftar PO punya saringan Semua / Barang / Layanan.

### Belum diputuskan
- PPN Partnership: penawaran dan SOF tanpa PPN, tetapi faktur instalasi dan bulanan untuk enterprise masih menambah PPN.

## Cetakan SAC & SHC (keputusan 24 Des 2026)

Menggantikan susunan SAC/SHC lama (daftar label–nilai). Kode: `src/routes/cert_docs.rs`; isian: `web/src/lib/wz/SacFields.svelte`.

- Kop dan footer tetap; judul + anak judul Inggris; isi berupa bilah navy bernomor seperti Formulir Berlangganan. Baris kosong tidak dicetak.
- **SAC, 2 halaman**: (1) para pihak, referensi, data layanan, aktivasi, detail teknis; (2) pelaksanaan (teknisi, jam, checklist dari SPK), hasil tes (standar, hasil, status dipilih NOC), foto bukti (maks. 4 foto SPK), pernyataan, TTD Teknisi | Pihak Pertama | Pihak Kedua.
- Detail teknis Network: tabel **Titik A / Titik B** (alamat, koordinat, gedung/ruang, perangkat, SN, port, konektor, ODP/core, IP, PIC) + bandwidth, VLAN, IP publik, panjang kabel. **Tanpa gambar jalur.**
- Detail teknis Cloud: data center, ruang/row, **nomor rack, posisi U**, sisi, daya, uplink, akses, perangkat dititipkan; tes daya A/B, uplink, suhu, ping.
- **SHC, 2 halaman**: (1) kotak **LULUS UJI COBA** (Network dengan uji coba) atau **BERFUNGSI DENGAN BAIK**, para pihak, referensi, layanan, hasil uji coba, serah terima, pernyataan "berfungsi sebagaimana mestinya", TTD; (2) kontak gangguan 24 jam, tingkat eskalasi, cara melapor.
- Kontak gangguan & eskalasi diatur di Pengaturan → Perusahaan ("Penanggung jawab | No. HP | Naik setelah", maks. 6). Kosong: telepon perusahaan + email legal; tabel eskalasi tidak dicetak.
- Standar tes bawaan (redaman >= -25 dBm, unduh/unggah >= 95%, latensi <= 10 ms, loss <= 0,5%) bisa diubah per dokumen; perlu dikonfirmasi NOC.


### Ejaan dan singkatan dokumen di layar (24 Des 2026)

- Singkatan yang tampil: **SOF** (bukan FAB), **SAC** (bukan BAA), **SHC** (bukan BAST), **MSA** (bukan PKS). Kode internal `doc_kind` tetap FAB/BAA/BAST/PKS. Judul cetak Inggris: "MASTER SERVICE AGREEMENT" (bukan Cooperation Agreement).
- "Berita Acara Aktivasi/Serah Terima" hanya dipakai sebagai nama resmi dokumen; di keterangan cukup SAC dan SHC.
- Ejaan baku: rak, jika (bukan bila), data center (dua kata), situs web, tandatangani, pindaian (bukan scan), diunggah, diperiksa (bukan direview), ditangguhkan (bukan disuspend), staf, C level (di kalimat). Akun pengirim disebut "Sistem", bukan no-reply.

### Perbaikan hasil cek kanvas (24 Des 2026)
- Staf tanpa level akses membuka halaman yang tidak boleh: tampil kartu "Anda tidak punya akses" + tombol "Kembali ke Ringkasan", bukan "Halaman ini gagal dimuat".
- HP: pilihan tab di baris atas daftar tidak boleh terpotong; jika tombol di sampingnya panjang, tombol turun ke baris berikutnya (rata kanan).
- HP: tombol di dialog konfirmasi mengikuti panjang teksnya, tidak dibagi sama lebar.
- Penawaran: halaman tanda tangan tidak boleh berisi tanda tangan saja; tiga poin S&K terakhir ikut pindah bersamanya.
- SHC: kontak gangguan 24 jam dan cara melapor ditaruh sebelum pernyataan, tanda tangan menutup dokumen (2 halaman).
- Judul faktur lunas: "KUITANSI" untuk akun bahasa Indonesia, "PAID INVOICE" untuk akun bahasa Inggris (keputusan 24 Des 2026). Nama file unduhan tetap PAID-INV-….

## Keputusan 24 Des 2026, batch dokumen & popup (menggantikan bagian lama bila bertentangan)
- Popup: isi bisa digulir, tombol Simpan selalu terlihat (berlaku untuk semua dialog). Pensil PIC hanya membuka PIC itu; "+ PIC" hanya untuk peran yang belum terisi. Popup notifikasi tanpa "Tandai semua dibaca" (hanya di halaman Notifikasi).
- Tidak ada data dinamis yang ditulis mati di dokumen: nama, alamat, nomor, tanggal, jatuh tempo, SLA, masa kontrak, dan penandatangan dari isian portal atau Pengaturan. Nama badan hukum dan ASN peering kami diisi di Pengaturan → Perusahaan.
- Penawaran: tanpa poin S&K "berlaku sampai" (sudah ada di kepala); S&K memakai {masa_berlaku} dan {jatuh_tempo}; Wise Cloud tanpa Lokasi Layanan; Wise Network memakai alamat dan koordinat cek coverage; prospek punya Nama PIC yang dicetak di "Kepada".
- Tidak ada kata "kemitraan"; namanya "Internet Partnership", pihaknya "Agen".
- SLA: Network General & Partnership 99%; Transit mengikuti paket (isian SOF, bawaan 99,5%); Managed tanpa SLA; Cloud 99,5%. Berlaku di SOF, SHC, MSA.
- Meterai: di kolom tanda tangan penanda tangan, berlabel "Meterai Rp10.000"; tanpa kotak cap terpisah.
- SOF: semua isian teknis bisa diisi di portal (kartu "Diisi tim kami" untuk staf, termasuk masa kontrak; kosong = nilai bawaan). IP Transit mencetak ASN peering kami.
- PO: baris Penagihan tanpa awalan "Barang:" / "Jasa:".
- Email aktivasi: judul isi "Aktivasi akun"; subjek tetap.
- SAC: kalimat hari & tanggal, tabel para pihak, Customer ID, nomor PO pelanggan, Product ID (kode produk, nomor layanan), jenis pekerjaan, media, antarmuka, kapasitas, rute, masa layanan, perangkat dipinjamkan, sinyal perangkat pelanggan, foto & grafik trafik, disetujui otomatis bila tidak dikembalikan 7 (tujuh) hari. Tanpa biaya instalasi/bulanan.
- SHC: sama untuk kepala dan referensi (plus nomor tiket); pemeriksaan kelayakan (Network); fasilitas yang diserahkan (Cloud); klausul 7 hari. Tanpa halaman baru paksa; bagian mengalir.
- PPN Internet Partnership: biaya bulanan (termasuk upgrade dan denda putus kontrak) tanpa PPN; instalasi tetap kena PPN. Berlaku di penawaran, SOF, dan faktur baru; faktur yang sudah terbit tidak diubah.
- Faktur bulanan Internet Partnership selalu terpisah dari layanan lain, termasuk untuk pelanggan yang memilih gabung faktur.
- Pengaturan › Perusahaan: isian berpasangan tanpa area kosong (nama badan hukum | NPWP, situs web | ASN, telepon | email penjualan, penagihan | keuangan, pengadaan | legal).

## Data demo (`seed-demo`)

Data demo harus punya contoh untuk semua alur: General (penawaran sampai MSA), Cloud, Managed jasa, proyek Managed bertermin 50-30-20 (SOF, faktur termin, MSA, SHC, tanpa SAC), dan Internet Partnership (SOF, faktur instalasi ber-PPN, SPK internal, SAC tanpa uji coba, SPK Partnership, faktur bulanan terpisah tanpa PPN; satu aktif, satu masih instalasi). Isian teknis SAC dan SHC terisi nilai contoh (IP 192.0.2.0/24, serial `SN-DEMO`). `seed-demo --remove` hanya menghapus data demo.

## SOF proyek, SHC, dan setoran kemitraan

- SOF proyek Managed: bagian biaya berisi "Biaya Proyek (Sekali Bayar)", tanpa jasa bulanan; bagian pembayaran tidak dipaksa pindah halaman.
- SAC/SHC: bagian teks terakhir ikut pindah halaman bersama tanda tangan (tanda tangan tidak sendirian). Layanan tanpa biaya bulanan memakai nama item penawaran.
- SOF Internet Partnership: bagian "Setoran Kemitraan" (BHP, USO). Nilai dari isian SOF oleh staf; kosong = dari Pengaturan › Perusahaan; keduanya kosong = "Belum diisi".

SAC Network: Point A = sisi kami (POP), Point B = lokasi pelanggan; data demo mengikuti. Tes latensi diukur ke CPE.

## Keputusan 25 Des 2026, format dokumen dan perorangan (menggantikan bagian lama bila bertentangan)

### Format cetakan
- Judul dan nama dokumen bahasa Inggris: QUOTATION, SERVICE ORDER FORM (SOF), INVOICE, PAID INVOICE, WORK ORDER (WO, dulu SPK), SERVICE ACTIVATION CERTIFICATE (SAC), SERVICE HANDOVER CERTIFICATE (SHC), PURCHASE ORDER. Isi dokumen tetap mengikuti bahasa akun. Menggantikan catatan judul cetak bahasa Indonesia dan "KUITANSI".
- QUOTATION, INVOICE, PAID INVOICE, PURCHASE ORDER satu format: kop logo lini, "Kepada" kiri dan fakta kanan, satu tabel No, SKU (khusus penawaran dan faktur tagihan), Deskripsi, Jml, Harga Satuan, Disc, Jumlah, Subtotal, DPP, PPN, Total, Terbilang, "Syarat & Ketentuan" bernomor.
- Tanda tangan dua pihak di semua dokumen: kita selalu di kiri, pihak kedua di kanan. QUOTATION dan PURCHASE ORDER: kiri "Hormat kami," (kami), kanan "Disetujui oleh," (pelanggan/vendor). INVOICE dan PAID INVOICE hanya kami; PAID INVOICE dengan cap LUNAS.
- SOF, WO, SAC, SHC satu format: kotak 4 sel (ID Pelanggan, Lini Layanan, Jenis Pesanan/Jadwal/Tanggal Aktivasi/Serah Terima, Manajer Akun), lalu 1. Para pihak, 2. Referensi, 3. Data layanan, lalu bagian khusus per dokumen, tanda tangan dua pihak di bawah. SAC tanpa kolom tanda tangan teknisi.
- Judul bagian huruf kalimat. Bilah di atas tabel menyatu jadi kepala tabel (tidak ada tabel dobel).
- SHC: kotak hijau "LULUS UJI COBA" (atau "BERFUNGSI DENGAN BAIK" tanpa uji coba / Cloud) tepat sebelum tanda tangan.
- Tanda tangan tidak boleh sendirian di halaman baru.
- Tulis **"faktur tagihan"** lengkap di semua teks Indonesia; "faktur" saja terbaca faktur pajak.

### Pelanggan perorangan
- Hanya Wise Cloud (colocation) dan Wise Managed; **Wise Network khusus perusahaan**. Total penawaran harus **di bawah Rp10 juta**. Dijaga di database (migrasi 0050).
- Verifikasi Dasar (KTP) cukup untuk memesan.
- Dokumen: tanpa nama PT, NPWP, PPN/DPP, bea meterai, dan faktur pajak; identitas NIK; pembayaran ke rekening Direktur (Pengaturan › Pembayaran). Nama penjual di blok tanda tangan **dikosongkan** (keputusan 27 Des 2026; tidak ada isian nama direktur).

### Alur Cloud
- Colocation/Cloud: Penawaran → SOF + MSA → faktur tagihan → **WO** → SAC. SAC dibuat saat WO selesai, bukan otomatis saat SOF ditandatangani.

## Keputusan 27 Des 2026
- Baris item penawaran/faktur tagihan: SKU jadi kolom sendiri di samping No ("-" bila produk tanpa SKU). Lini tidak diulang per baris (kecuali faktur gabungan beda lini); kode SVC tetap.
- Referensi faktur tagihan = nomor penawaran asal, tanpa dobel (menggantikan "SVC, SOF").
- Dokumen layanan tidak memuat data pihak kami (tidak ada "Para pihak" atau "Penyedia") dan tidak mengulang yang sudah tertulis di atas.
  SOF: 1. Penanggung jawab, 2. Informasi perusahaan, dst.; tanpa bagian Referensi dan Data layanan; "Layanan" dan "Lokasi" ada di "Rincian layanan"; nomor penawaran cukup di baris S&K.
  WO, SAC, SHC: "Data pelanggan" (label–isian), "Referensi", "Rincian layanan" (tanpa lini layanan). Kontak lokasi tidak dicetak, kecuali satu di data pelanggan WO untuk teknisi.

## Keputusan 28 Des 2026, Formulir Berlangganan (menggantikan semua bagian SOF lama bila bertentangan)
- Pembuat isi SOF: `src/routes/sof.rs`; blok gambar `SofBlock::{Items, Cols, Numbered, ...}` di `billing_pdf.rs`.
- Tata letak: label–nilai dua kolom berdiri sendiri dengan garis tipis antar baris; satu ukuran huruf isi; pernyataan rata kanan-kiri; judul tidak boleh tertinggal tanpa isi; tanda tangan tidak sendirian. Kotak "Meterai Rp10.000" di kolom tanda tangan pelanggan (perusahaan saja). Nama direktur kosong sampai disetujui.
- Istilah: **NRC** (biaya sekali bayar, menggantikan OTC di SOF dan catatan faktur), **MRC** (bulanan), **WO** (dulu SPK).
- Biaya layanan: nama + harga tebal, "SKU, qty × harga", lalu "Rincian:" berpoin dari deskripsi produk (satu baris = satu poin). Deskripsi kosong = tanpa judul Rincian.
- Semua data dinamis: kategori produk = "Layanan"; lokasi dari produk (cloud) atau alamat instalasi; spesifikasi dari deskripsi produk; daya colocation (`products.power_amp`) dan tarif daya tambahan (`products.excess_product_id`) dicetak di "Biaya lainnya". Penawaran menyimpan `install_days` dan `work_months` (diisi sales); pelanggan memilih `install_date` dan `bill_period` (bulanan / 3 bulanan) saat menyetujui.
- Tagihan terbit tanggal 1; simulasi dihitung dari jadwal instalasi (prorata). Network: tagihan bulanan mulai dari SHC (jadwal + 7 hari); Cloud dari SAC; Managed dari WO.
- Kontak pelanggan: Keuangan, Administrasi, Legal, Teknis selalu tampil ("-" bila kosong). Tanpa kontak lokasi. Alamat penagihan hanya bila berbeda. Reverse DNS hanya bila diisi.
- Network: "Informasi teknis" dan "Titik terminasi" hanya isian pelanggan; isian "Dari Kami" (routing, mode port, IP P2P, Sisi A, ASN peering) hanya di SAC. Transit: Mode Routing BGP, MTU, IPv6, Jumbo, Data BGP + paragraf RIR/RPKI, tanpa titik terminasi.
- Pembayaran: rekening dari Pengaturan; konfirmasi ke email Finance (`finance@artawise.com`, migrasi 0051); perorangan tanpa nama rekening, tanpa faktur pajak/PPN.
- Aturan hukum di Pernyataan Pelanggan: Cloud ditangguhkan setelah menunggak 3 bulan berturut-turut, Network 1 bulan; putus dini = seluruh sisa kontrak; SAC dianggap setuju 7 hari; SHC dianggap setuju bila tanpa keluhan selama uji coba; potongan SLA = biaya bulanan ÷ hari bulan itu × jam di atas batas ÷ 24; harga boleh disesuaikan saat perpanjangan (pemberitahuan 60 hari); batas tanggung jawab 1 bulan biaya (proyek: nilai jasa); tanpa klausul sengketa.
- Colocation: perangkat ditahan sampai lunas; tidak ditebus 6 bulan sejak pemberitahuan tertulis → dijual/lelang dengan kuasa lewat formulir (perorangan: sisa hasil dikembalikan, data dihapus tanpa diakses).
- **Perorangan tanpa MSA** (`ensure_pks` dilewati).
- Managed Remote: MRC saja, jatuh tempo 21 hari, 8 poin Ketentuan Layanan (kunjungan sesuai jadwal teknisi; menunggak 1 bulan = kerja dihentikan, akses ditahan, tagihan baru berhenti sampai lunas).
- Proyek Managed: termin 50/30/20 jatuh tempo 7/7/14 hari; waktu pengerjaan maksimal 3 bulan (bisa diubah di penawaran); garansi 30 hari sejak SHC; 4 poin Ketentuan Layanan.
- Smarthand dan jual beli perangkat **tidak punya SOF**.
- Belum diubah (menyusul): S&K penawaran (`docs/SK_PENAWARAN.md`), pasal MSA, SAC/SHC/WO format baru.

## Keputusan 29 Des 2026, Wise Cloud (penawaran, SOF, undangan, alur)
Menggantikan bagian lama bila bertentangan.

### Penawaran (perusahaan/perorangan × calon pelanggan/terdaftar)
- Judul tetap bahasa Inggris (QUOTATION, SERVICE ORDER FORM). Tanda kurung hanya pada judul kotak/bagian NRC dan MRC; selebihnya cukup "NRC" dan "MRC".
- Kolom Jml, Satuan (`products.uom`, migrasi 0052, diisi di Produk "Satuan Jumlah"), Jenis; tanpa diskon dan tanpa baris kelompok. Tanpa Lokasi Layanan.
- Total dua kotak bersebelahan: "NRC (sekali bayar)" dan "MRC (bulanan)" atau "MRC (triwulan)" dengan jumlah per periode (3 × bulanan).
- "Target aktif" = tanggal yang diisi pelanggan di permintaan layanan; bukan pelanggan terdaftar tidak punya baris ini. "Pembayaran" hanya satu periode (yang dipilih).
- Perorangan: pengirim "Wise Cloud", tanpa PPN, nama merek di bawah nama. Nomor HP selalu `+62` di depan.
- S&K 16 poin (`docs/SK_PENAWARAN.md`): menunggak 3 bulan berturut-turut = ditangguhkan dan tagihan baru dihentikan; colocation: perangkat ditahan, tidak ditebus 6 bulan dapat dijual/lelang. Muat satu halaman.

### SOF
- Bagian "NRC (sekali bayar)" dan "MRC (bulanan)". "Target Aktif" = tanggal dari permintaan layanan; bila tidak ada, "Maksimal N hari kerja…".
- Tanda tangan: Pihak Pertama = nama akun Direktur (`staff_level = ADMINISTRATOR`), "Direktur" (perorangan, "Pemilik"); gambar tanda tangan hanya bila Direktur yang menyetujui. **SOF tanpa kotak meterai** (meterai di MSA).
- Kontak yang sama dengan penanggung jawab ditulis "Sama dengan penanggung jawab".

### Tanda tangan semua dokumen
- Satu ukuran: garis 25 mm di bawah keterangan, lebar 58 mm, gambar maksimal 46 × 15 mm (`SIGN_LINE`, `SIGN_IMG_W`, `SIGN_IMG_H`).

### Undangan akun perorangan (`/register`)
- Semua wajib: kata sandi, nama sesuai KTP, nama merek (`customers.brand_name`, migrasi 0053), NIK, HP, tempat dan tanggal lahir (minimal 17 tahun), alamat sesuai KTP, foto KTP.
- Empat kontak (Keuangan, Administrasi, Legal, Teknis) diisi (nama, HP, email; tanpa jabatan) atau dicentang "Sama dengan penanggung jawab". Penanggung jawab otomatis "Owner"/Pemilik.
- Wizard 5 langkah segaya perusahaan (tanpa langkah Perusahaan): Akun → Data Diri → Kontak → Dokumen (KTP) → Konfirmasi (ringkasan + dua pernyataan).

### Permintaan layanan
- "Target Aktif" dipilih lewat pemilih tanggal (tidak boleh sudah lewat); isian teks lama tetap tampil apa adanya.

### Alur Wise Cloud
- Penawaran → SOF → faktur tagihan NRC + draf MSA (perusahaan) → MSA ditandatangani → SAC → layanan aktif. SAC perusahaan tidak bisa ditandatangani sebelum MSA sah. Perorangan tanpa MSA.
- Masa kontrak layanan dihitung sejak SAC (`user_services.contract_end`).
- MRC pertama terbit tanggal 1 setelah SAC (prorata + periode berjalan). Layanan ditangguhkan tidak ditagih; diaktifkan kembali tanpa tagihan mundur.
- Tugas penangguhan: 3 bulan tunggakan, atau faktur tertunggak berumur 3 bulan (pelanggan triwulan).
- Denda putus kontrak Cloud = seluruh sisa masa kontrak (lini lain masih 50%, menunggu pembahasan).
- Belum diubah: pasal MSA (Pasal 10 masih menulis denda 50%), Network, Managed, Partnership.

## Keputusan 29 Des 2026, manajer akun

- Tiap pelanggan dan prospek punya **satu manajer akun** (`account_manager_id`, migrasi 0054, `src/routes/am.rs`). Tidak berganti sendiri; hanya lewat tombol **Pindahkan** di detail pelanggan / detail prospek, khusus C level dan Direktur, dan tercatat di log audit (`customer.manager_changed`, `prospect.manager_changed`). Manajer akun baru mendapat notifikasi.
- **Sales hanya melihat pegangannya sendiri**: daftar prospek, penawaran, pelanggan (ringkasan), pesanan, permintaan layanan, dokumen layanan, harga khusus, tindak lanjut; halaman dan berkas milik orang lain dijawab "tidak ditemukan". Berlaku untuk staf berdivisi Sales saja (termasuk Manager Sales). C level, Direktur, dan staf yang juga punya divisi lain tidak dibatasi.
- **Dokumen lama tetap memakai nama lama**: manajer akun disimpan per dokumen layanan dan SPK saat dibuat; SOF, SAC, SHC, dan WO mencetak nama yang tersimpan itu, bukan pembuat penawaran.
- **Perusahaan dobel ditolak** saat menambah/mengubah prospek dan saat mengundang: "Perusahaan sudah terdaftar dan dipegang manajer akun lain. Hubungi C level atau direktur jika perlu dipindahkan." Nama manajer akun tidak disebut. Yang dicocokkan: nama perusahaan (tanpa "PT/CV/Tbk", titik, spasi, huruf besar-kecil), domain email kantor (Gmail, Yahoo, dan sejenisnya tidak dihitung), nomor telepon; perorangan cukup email dan telepon.
- **NPWP** baru ada saat pendaftaran: kalau sama dengan pelanggan lain, pendaftaran tetap masuk dan C level serta Direktur diberi notifikasi untuk mengecek.
- Pengundang atau pembuat prospek yang bukan sales (mis. Direktur) bisa memilih manajer akun; bawaannya "Saya sendiri". Sales selalu dirinya sendiri.
- Data lama: manajer akun diisi dari pembuat penawaran terakhir, kalau belum ada dari yang mengundang / membuat prospek.

## Keputusan 29 Des 2026, Wise Network (lokasi, penawaran, SOF, MSA; menggantikan bagian lama bila bertentangan)

### Lokasi layanan
- Bandwidth internet dan global transit & content: pelanggan memilih titik interkoneksi (daftar di Pengaturan, bawaan CYBER1, IDC 3D, MTEN) dan wajib mengisi Titik B (perangkat pelanggan). Titik A (perangkat kita) tidak diisi, dicatat di SAC.
- Fiber optik internet: pelanggan mengisi alamat + koordinat (Titik B). Titik A (ke POP) dicatat di SAC.
- Fiber optik backhaul: pelanggan mengisi Titik A (titik interkoneksi) dan Titik B (alamat + koordinat).
- Calon pelanggan (belum member): sales yang mengisi di Cek Coverage pada halaman prospek. Cek coverage wajib sebelum penawaran Wise Network, kecuali perubahan layanan yang sudah berjalan.
- Penawaran tidak mencetak Titik A sama sekali (backhaul: titik interkoneksi pilihan pelanggan tercetak sebagai Lokasi Layanan). SOF mencetak baris Titik A: "Dicantumkan di SAC" untuk bandwidth, transit, dan fiber internet.
- Permintaan layanan Managed: lokasi opsional. Cloud: tanpa lokasi. Migrasi 0055.

### Penawaran dan S&K
- S&K dicetak dua kolom kanan-kiri dengan jarak baris normal; boleh 2 halaman, jangan dirapatkan.
- NRC tidak punya "Rincian"; hanya MRC.
- Tag S&K Network: `[fiber]`, `[interkoneksi]`, `[backhaul]`, `[internet]` (semua selain backhaul).
- Backhaul: tanpa poin IP publik dan larangan jual; boleh mengangkut trafik pelanggan mereka, izin dan regulasi ditanggung pelanggan.
- SHC dianggap disetujui bila sampai akhir masa uji coba tidak ada keluhan tertulis.
- Berhenti sebelum kontrak habis: bayar penuh sisa masa kontrak, kecuali SLA tidak tercapai 3 bulan berturut-turut (Cloud dan Network).
- Bahasa: kalimat lengkap dan formal, bukan potongan "A: B; C".

### MSA
- Pasal 4: penangguhan Cloud setelah 3 bulan tunggakan, Network dan Managed 1 bulan; tagihan baru tidak terbit selama ditangguhkan.
- Pasal 5: potongan SLA = MRC ÷ jumlah hari bulan itu × jam gangguan di atas batas ÷ 24.
- Pasal 10: biaya seluruh sisa masa kontrak. Istilah NRC, bukan OTC.
- Pasal 10 (colocation): perangkat ditahan sampai lunas; tidak ditebus 6 bulan sejak pemberitahuan tertulis dapat dijual atau dilelang, kuasa diberikan lewat perjanjian.
- Meterai di ujung kiri garis tanda tangan (MSA, SPK mitra, kuitansi).

### Belum dibahas
- Partnership (SOF masih "masalah teknis"), transit masih kontrak maksimal 1 tahun.

## Keputusan 29 Des 2026, lokasi per kategori dan titik interkoneksi
- Pesanan Baru (katalog) memakai isian yang sama dengan Permintaan Layanan: lokasi, koordinat, Target Aktif, Lampiran. Komponen bersama `web/src/lib/wz/SiteFields.svelte`.
- Kategori produk punya "Kebutuhan lokasi" (`product_categories.location_need`): FIBER (titik B + koordinat), BACKHAUL (titik A + B + koordinat), BANDWIDTH / TRANSIT (titik A + B), OPTIONAL, NONE. Kosong = mengikuti lini (Network FIBER, Managed OPTIONAL, Cloud NONE). Bila diisi, ini juga menentukan jenis dokumen (fiber, backhaul) mendahului nama produk.
- Permintaan Layanan: "Jenis Layanan" = daftar kategori lini yang dipilih, disimpan di `service_inquiries.category_id`.
- Bandwidth / transit: titik A dipilih pelanggan dari daftar titik interkoneksi, titik B perangkat pelanggan. Perangkat kita di titik A tetap diisi di SAC.
- Titik interkoneksi diatur di Pengaturan > Perusahaan (daftar, tambah dan hapus satu per satu). Tidak ada daftar bawaan di kode. Bila kosong, form memberi tahu dan S&K mencetak "titik yang disepakati".
- Halaman Pesanan sales menampilkan titik, koordinat, Target Aktif, dan lampiran pesanan (`/backend/orders/{id}/file`).
- Pesanan Baru: pilih "Lini Layanan" dahulu, baru "Layanan". Lini yang perlu Verifikasi Lanjutan tampil nonaktif di pilihan lini.
- Pesanan katalog memberi notifikasi portal dan email, sama seperti Permintaan Layanan. Penerima keduanya: manajer akun pelanggan, Administrator, dan C-level; pelanggan tanpa manajer akun diberitahukan ke seluruh sales.
- Label isian memakai "(Opsional)" dengan O besar, dan "Jenis Layanan" dengan huruf besar di tiap kata.

## Keputusan 29 Des 2026, mode pemeliharaan di Pengaturan

- Pengaturan > Perusahaan punya kartu "Mode Pemeliharaan": centang aktif, Perkiraan Selesai (wajib bila aktif), Catatan (Opsional), tombol Simpan sendiri. Hanya Administrator yang bisa membuka Pengaturan.
- Saat aktif, Administrator dan C-level tetap bisa memakai portal; pelanggan, pengunjung, dan staf lain melihat halaman "Sedang pemeliharaan". Halaman masuk (/auth), berkas statis, /healthz, dan /api/public tetap jalan.
- Env `MAINTENANCE_UNTIL` tetap berlaku dan menyalakan mode ini tanpa memandang pengaturan, dengan pengecualian akses yang sama.

## Keputusan 29 Des 2026, penawaran Wise Managed
- Format sama dengan Cloud: kolom Jml, Satuan, Jenis; tanpa diskon; kotak NRC dan MRC bila keduanya ada (satu jenis biaya = satu blok total). Lokasi Layanan dicetak bila ada.
- S&K hanya sesuai isi penawaran (tag `[bulanan]`, `[jasa]`, `[proyek]`, `[barang]` di `docs/SK_PENAWARAN.md`). Lama pengerjaan proyek mengikuti isian penawaran (bawaan 3 bulan).
- Sebutan di S&K: WO, SHC (bukan SPK atau "Berita Acara").

## Keputusan 29 Des 2026, bea meterai di faktur tagihan
- Faktur tagihan perusahaan senilai Rp10 juta ke atas (termasuk PPN) menambah baris "Bea meterai" Rp10.000 ke total. Berlaku di semua jalur pembuatan faktur (trigger database, migrasi 0057). Perorangan tidak dikenai.
- Faktur yang sudah terbit tidak diubah.
- Kotak "Tempat meterai" hanya ada di faktur tagihan yang sudah lunas (paid invoice), tidak di faktur tagihan yang belum dibayar.

## Keputusan 29 Des 2026, tata letak S&K
- Semua S&K / pernyataan bernomor di dokumen (penawaran, faktur tagihan, pesanan pembelian, formulir berlangganan, dokumen layanan) dua kolom kiri-kanan dan rata kanan-kiri. Baris terakhir tiap paragraf rata kiri. MSA: kedua kolom bahasa juga rata kanan-kiri.

## Keputusan 29 Des 2026, MSA di depan
- Semua layanan yang memakai MSA menandatanganinya di depan: Cloud dan Network (General, Transit) bersama SOF; proyek Managed sebelum WO. SAC perusahaan Cloud/Network tidak bisa ditandatangani sebelum MSA sah.
- Tanpa MSA: Partnership, Managed selain proyek, dan perorangan.
- Portal tetap berbahasa Indonesia (menu "Surat Perintah Kerja"), judul dokumen cetak berbahasa Inggris (WORK ORDER, dst.). Tulisan "OTC" di portal dan dokumen diganti "NRC".
- WO (dokumen internal): tanda tangan hanya "Diterbitkan oleh" (manager pembuat WO, kiri) dan "Diterima oleh" (teknisi lapangan atau PIC vendor, kanan), tanpa tanda tangan pelanggan. Alamat cukup di "Lokasi". SN, IP perangkat, dan Laporan berupa titik-titik sampai diisi.

## Work Order Colocation (31 Des 2026)

- Berlaku untuk WO dari SOF Colocation (kategori produk COLOCATION); WO lini lain tidak berubah. Kode: `src/routes/wo_colo.rs`, `ColoWo.svelte`, `ColoAccess.svelte`, migrasi 0060.
- Saat terbit: jenis pekerjaan (Aktivasi baru, Penambahan perangkat, Pencabutan perangkat, Upgrade, Downgrade, Relokasi, Gangguan / perbaikan, Berhenti layanan), penanggung jawab, ruang/baris, no. rack, sisi rack, PDU, jenis akses (P2P atau vRouter CHR/pfSense/OPNsense). Lokasi dan daya dari produk. Satu baris perangkat per unit yang dipesan (rak penuh: ditambah sendiri).
- Data teknisi di WO: nama, ID karyawan, No. HP (diisi di akun staf), peran penanggung jawab/pendamping. Vendor: isian NOC. KTP tidak dicetak.
- Layar WO Colocation satu kolom ke bawah (teknisi memakai HP): perangkat berupa baris ringkas; info teknisi dan lokasi tidak diulang di kartu atas. Menu dan layar berbahasa Indonesia memakai "Surat Perintah Kerja"; judul PDF tetap WORK ORDER. Di PDF baris vRouter ada di bagian akses.
- Progres (selesai), foto dan laporan ada di tab Checklist; kartu atas hanya Referensi, Jadwal, Instruksi. Perorangan tampil dengan nama merek.
- Layar WO: tab Perangkat, Data Teknis, Daftar Periksa; data baru bisa diubah setelah tekan Edit. Nomor urut perangkat tidak pernah dipakai ulang. Label teks saja: baris 1 `ENT0013 - 01 - WEB`, baris 2 `R02 - U18`; label kabel `AKSES - DC02 G1/0/17`, `BMC - OOB01 G1/0/18`.
- Password (vRouter, BMC) disimpan terenkripsi, tidak pernah dicetak, setiap dibuka tercatat di log audit. Login vRouter: NOC dan pelanggan. BMC sementara diisi teknisi; NOC menyimpan password baru dan yang sementara terhapus. Pelanggan tidak melihat BMC.
- IP akses tertutup diisi pelanggan di halaman SOF, dikonfirmasi teknisi.
- Selesai hanya bisa jika setiap butir daftar periksa punya foto dan dicentang, serta merek/SN/posisi U semua perangkat terisi. Butir tanpa foto tidak bisa dicentang.
- Daftar periksa mengikuti jenis pekerjaan (aktivasi/penambahan, pencabutan/berhenti, relokasi, upgrade/downgrade, gangguan) dan jenis akses (`wo_colo::checklist`). Disusun ulang bila jenisnya diubah. Di PDF dua kolom, dibaca ke bawah. Di bawahnya: Jam Mulai dan Jam Selesai baris terpisah (kiri), Pemakaian Daya dan Laporan (kanan). Jam Mulai = waktu tombol "Sudah di Lokasi" (atau berangkat), Jam Selesai = waktu "Tandai Selesai".
- Nomor HP/telepon di WO selalu berformat +62 812-0000-0000 (`util::pretty_phone`), termasuk data lama yang diawali 0.
- Status dicetak sebagai kolom keempat di kotak ringkasan (ID Pelanggan, Jenis Pekerjaan, Jadwal, Status), bukan di bawah tanggal.
- PDF satu nomor, dua status: **Terbit** (2 halaman, dibekukan saat teknisi mulai, `?v=issued`) dan **Selesai** (ringkasan, lampiran datek per perangkat, foto). SAC mengambil rak dan daftar perangkat dari WO.

- Log Audit: Detail tiap baris bisa dibuka bersamaan; membuka satu tidak menutup yang lain (31 Des 2026).
- Kolom tanggal/jam tidak boleh terpotong (Safari): di bar saringan lebarnya minimal 168px di tablet/desktop.
- Nomor telepon genggam selalu disebut "No. HP" (bukan Seluler), di layar, formulir dan dokumen.
- Label nomor HP orang: Indonesia "No. HP", Inggris "Mobile No." (bukan Mobile, Mobile Phone, Mobile number, atau Phone). Nomor kantor/perusahaan tetap "Telepon" / "Phone".
- PDF WO Colocation berbentuk surat perintah: bagian 1 "Penugasan" berisi data Manager yang bertanda tangan (nama, jabatan, ID karyawan, email), lalu kalimat "Dengan ini menugaskan teknisi kami:" (tanpa nama lini atau PT, berlaku untuk perorangan dan perusahaan; vendor disebut namanya), data teknisi, dan catatan "Data teknisi di atas adalah benar dan yang bersangkutan ditugaskan melaksanakan pekerjaan di bawah ini. Mohon diberikan akses sesuai jadwal." Bagian 2 pelanggan dan layanan. Pemberi tugas: pembuat WO bila Manager, kalau bukan Manager NOC; tanpa Manager aktif, pembuat WO. Tanda tangan: Manager (kiri) dan teknisi penanggung jawab (kanan). Instruksi hanya dicetak bila NOC menulisnya.
- Di PDF WO, No. HP dan email teknisi masing-masing satu baris; nama PIC lokasi dan No. HP PIC juga dipisah.
- PDF WO: rincian layanan tidak memuat data jaringan. Data akses, vRouter, bandwidth, DNS, switch dan BMC ada di bagian Data teknis. Jarak, tabel dan judul bagian memakai gaya yang sama persis dengan dokumen lain (tidak ada ukuran khusus WO); isi mengalir mengisi halaman penuh (tanpa pemisah halaman paksa sebelum Data teknis).
- Urutan bagian PDF WO: 1 Penugasan, 2 Pelanggan dan layanan, 3 Perangkat, 4 Data teknis (teks akses dan BMC dulu, tabel port di bawahnya), 5 Checklist dan hasil.
- Di PDF WO: kontak lokasi di bawah judul kecil "PIC Lokasi" dengan label "Nama" dan "No. HP" (tanpa kata PIC di tiap label); nomor penawaran tidak dicetak di WO Colocation (cukup nomor SOF) supaya halaman 1 tidak menabrak ornamen; baris rak hanya "Rack" (nomor dan sisi), tanpa PDU dan daya.
- Baris Layanan di WO hanya memuat layanan; biaya sekali bayar (instalasi, NRC) tidak ditulis.
- Switch akses dan switch BMC diisi per perangkat (otomatis disalin dari perangkat sebelumnya).
- WO Colocation, Data teknis (PDF dan layar teknisi): teks dua kolom tanpa kotak di atas tabel. vRouter: kiri vRouter (Tipe, Bandwidth, DNS) lalu Akses publik (VLAN, IP, Gateway); kanan Akses tertutup (VLAN, IP dari pelanggan) lalu BMC (VLAN, Gateway, DNS) sejajar dengan Akses publik. Tanpa IPv6. P2P: kiri Akses publik (Bandwidth, DNS), kanan BMC. Tabel vRouter hanya Switch dan Port akses tertutup plus BMC; tabel P2P per perangkat Switch, Port, VLAN, IP dan IPv6, Gateway plus BMC.
- Istilah: Akses publik dan Akses tertutup (bukan LAN atau privat). Label Indonesia hanya huruf awal yang besar; singkatan (IP, VLAN, DNS, BMC, PIC) tetap besar.
- Istilah Indonesia untuk checklist: "Daftar periksa". Di WO Colocation tiap butir punya tombol "+ Foto" (foto menempel ke butirnya, tampil sebagai gambar kecil di baris itu dan jadi keterangan foto di PDF). Setiap butir wajib berfoto. Foto besar diperkecil di HP sebelum dikirim.
- PDF WO, Perangkat: kotak bergaris, lengkap No, Jenis, Merek / model, SN, Posisi (walau merek dan U juga ada di Data teknis). Perangkat tidak punya nama wajib, hanya Catatan (boleh kosong, isian bebas, mis. "Web01-server utama") yang ditulis setelah nomor urut: daftar perangkat, tab Data Teknis, label cetak (ID pelanggan - nomor - catatan), dan di PDF kolom Catatan paling kanan di tabel Perangkat (kosong di WO Terbit untuk ditulis teknisi, terisi di WO Selesai).
- Nomor urut di layar memakai gaya baku `wz-sec__num` (lingkaran 22px, latar biru muda, angka biru), bukan lingkaran biru penuh.
- Kartu "Foto & File" di WO Colocation hanya untuk WO vendor. Teknisi sendiri mengunggah foto lewat butir Daftar Periksa saja. WO selain Colocation tidak berubah.
- Layar WO Colocation: kartu Teknisi di bawah kartu Referensi, di atas tab. Baris perangkat ringkas hanya merek/model, jenis dan posisi U. Setelah baris diketuk, baris jenis dan posisi U di bawah judul disembunyikan (tidak dobel), lalu detail berupa baris label dan isian: Jenis, SN, Posisi U, Daya, Outlet PDU, Catatan (catatan tidak jadi judul). Tombol pilih perangkat di Data Teknis: nomor - merek/model. Label cetak tetap ID pelanggan - nomor - catatan.
- Layar WO Colocation di HP: daftar perangkat satu baris ringkas (nomor, nama, merek dan U); jenis, SN, daya dan tombol baru muncul saat baris ditekan, lencana hanya bila belum lengkap. Kartu atas tidak mengulang judul dan nomor WO.

## Verifikasi teknisi lewat QR (2 Jan 2027)

- PDF WO Colocation (Terbit dan Selesai) mencetak QR di antara kedua tanda tangan, dengan tulisan "Scan untuk verifikasi teknisi" dan domain resmi (`APP_URL`). Link `/v/{token}`, token acak per WO (migrasi 0063), tanpa login.
- Selama WO berjalan (belum selesai atau dibatalkan): "WO VALID", nomor WO, jadwal, lokasi, foto, nama, ID karyawan (vendor: nama perusahaan) dan peran teknisi. Setelah selesai atau dibatalkan: "TIDAK BERLAKU" tanpa data teknisi. Token salah: "TIDAK DIKENAL". Selalu tampil nomor NOC.
- Foto wajah teknisi hanya diunggah NOC dari kartu Teknisi di layar WO. Foto teknisi menempel ke akun staf (dipakai lagi di WO berikutnya), foto teknisi vendor menempel ke WO. Kode: `src/routes/wo_verify.rs`.
- WO vendor di PDF: teknisi ditulis Penanggung Jawab, Perusahaan, No. HP (tanpa ID karyawan dan email).
- Foto Pekerjaan di PDF Selesai mengalir di bawah tanda tangan, tidak dipaksa ke halaman baru.
- IP akses tertutup (isian pelanggan) tidak dicetak di PDF Terbit: berupa titik-titik untuk ditulis teknisi setelah konfirmasi. Baru tercetak di PDF Selesai, dengan "(dikonfirmasi)" bila sudah ditekan Konfirmasi.
