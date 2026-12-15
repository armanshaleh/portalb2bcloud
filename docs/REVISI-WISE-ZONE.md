# Backlog revisi: Wise Zone

Status: **dikumpulkan dulu (belum dikerjakan)**. Dibahas lewat tanya jawab sebelum mulai coding.
Logo asli: `docs/brand/wise-zone-light.png` (untuk latar terang) dan `docs/brand/wise-zone-dark.png` (teks putih, untuk latar gelap).

## 1. Rebranding
- [ ] Nama aplikasi menjadi **Wise Zone** (judul, login, email, PDF, notifikasi, README).
- [ ] Pakai logo Wise Zone versi terang/gelap sesuai mode.
- [ ] Wise Zone **seluruhnya enterprise**. Tiga kategori layanan **Wise Zone Enterprise** (berfaktur/non-faktur mengikuti tipe customer: ENT berfaktur, IND non-faktur):
  - **Wise Cloud** dibagi dua:
    - **Enterprise** (di Wise Zone): colocation, dedicated server. Produk katalog → customer order sendiri.
    - **Retail** (di **WHMCS**, sistem terpisah): hosting, VPS, VPN, layanan kecil; tagihan ikut tanggal beli
      (tanpa pro-rata). **Sama sekali terpisah** dari Wise Zone (tanpa tautan/integrasi). Masih wacana, bukan fokus.
    - Customer retail yang naik ke dedicated/colocation diproses sebagai **prospek baru** di Wise Zone.
  - **Wise Network**: internet fiber optik, bandwidth, IP transit, content. Wajib **FAB**.
  - **Wise Managed**: jasa (setup jaringan kantor, setup router provider, dll.). Berbasis lingkup pekerjaan.

## 2. UI/UX
- [ ] Hapus semua emoji (menu, tombol, status); ganti dengan ikon garis yang konsisten.
- [ ] Gaya dasar tetap *liquid glass*, mode terang dan gelap, di halaman depan (login, registrasi) dan backend.
- [ ] Tata letak rapi dan konsisten: hierarki tombol (utama, sekunder, bahaya), spacing, tabel, form,
      status hover, fokus, loading, dan keadaan kosong. Tidak boleh ada elemen yang meleset.
- [ ] Hindari kesan "template AI": tipografi, warna, dan komponen mengikuti identitas Wise Zone.

## 3. Procurement (backend)
- [ ] Kirim **PO ke vendor**: dibuat jadi PDF dan dikirim lewat email.
- [ ] Barang/jasa yang dibeli: sewa rack, perangkat, bandwidth, dark fiber (dan sejenisnya).
- [ ] **Approval PO sebelum dikirim:** nilai **≤ Rp1.000.000 disetujui CTO**; **> Rp1.000.000 wajib Direktur**.
- [ ] Usulan fitur (umum di aplikasi procurement, dikonfirmasi lewat tanya jawab):
  - Data vendor/supplier (kontak, NPWP, rekening, kategori, dokumen)
  - Purchase Request (PR) internal + approval
  - RFQ / permintaan penawaran ke beberapa vendor + perbandingan harga
  - Purchase Order (PO), PDF bernomor, kirim email ke vendor, status (draft, dikirim, dikonfirmasi, diterima sebagian/penuh, selesai, batal)
  - Penerimaan barang/jasa (GRN / BAST vendor)
  - Tagihan vendor + pencocokan PO, penerimaan, dan invoice (3-way match)
  - Pembayaran ke vendor (catatan dan bukti transfer)
  - Penilaian kinerja vendor (ketepatan waktu dan kesesuaian)
  - Laporan pengeluaran per vendor, per kategori, per periode
  - Kaitan ke layanan customer (biaya per layanan, margin)

## 4. Legal
- [ ] Menu **Legal** untuk semua kontrak dan berita acara, mulai dari aktivasi awal customer.
- [ ] Dokumen **dibuat otomatis dari data customer terverifikasi** (nomor, identitas, layanan, tanggal terisi sendiri),
      lalu PDF ditandatangani dan diunggah ulang.
  - BA (Berita Acara)
  - BAA (Berita Acara Aktivasi)
  - BAST (Berita Acara Serah Terima)
  - PKS (Perjanjian Kerja Sama)
  - Kontrak yang sudah ada (MSA, SLA, NDA, addendum) dipindah ke sini.

## 5. Marketing & sales
- [ ] Buat **quotation**, bisa untuk **calon customer yang belum terdaftar** (prospek/lead).
- [ ] **Kirim quotation lewat email** ke customer terdaftar atau calon customer (PDF terlampir).
- [ ] Data prospek minimal:
  - **Enterprise:** nama PT + email.
  - **Personal:** nama lengkap + email pribadi.
- [ ] Setelah SPH disetujui → otomatis **link undangan** untuk mengisi semua data (registrasi + KYC).
- [ ] **FAB (Formulir Aplikasi Berlangganan)** = data perusahaan yang dilengkapi customer saat registrasi
      (lewat undangan) **+ produk dari SPH yang disetujui** di bagian bawah → export PDF → TTD basah + meterai →
      diunggah ulang → diverifikasi. Tidak ada form FAB terpisah.

## Alur yang diusulkan (menunggu konfirmasi)
1. **Sales:** prospek (nama PT/nama lengkap + email) → SPH (PDF + email, setujui online) → disetujui →
   otomatis link undangan → registrasi + KYC lengkap → verifikasi → lanjut alur per kategori.
2. **Per kategori setelah terverifikasi:**
   - Wise Cloud (**alur pendek dari user**): **SPH → order → PKS**.
     Tagihan mulai **setelah order** (disetujui); PKS di akhir sebagai penguat.
     Order boleh disetujui **Direktur, CTO, atau Manager**.
   - Wise Network (**alur resmi dari user**, tiap dokumen: PDF otomatis → TTD basah → scan diunggah → diverifikasi):
     1. **SPH** (Surat Penawaran Harga) dibuat sales → disetujui customer, TTD basah.
     2. **FAB** diisi customer → TTD basah + **meterai**.
     3. **BA** jadwal aktivasi (sepakat tanggal dengan customer) + **SPK** untuk teknisi.
     4. Teknisi aktivasi di lapangan (tarik kabel, pasang closure, OTB, dll.).
     5. **BAA**: pekerjaan teknisi selesai sampai layanan aktif.
     6. **Trial**: bila belum cocok → penyesuaian (bisa berulang).
     7. **BAST**: layanan terdeliver 100%.
     8. **PKS** diterbitkan.
   - Aturan tagihan Wise Network:
     - **OTC** (biaya sekali/instalasi) ditagih **setelah BA**; BA memuat persetujuan aktivasi dan tanggal bayar OTC.
     - OTC **bisa dibayar penuh atau 3 termin**: **50% DP**, **30% setelah BAA**, **20% setelah BAST**.
     - **SPK baru terbit setelah OTC lunas**, atau setelah **DP 50%** bila memakai termin.
     - Tagihan langganan mulai **setelah BAST**.
     - **Trial 7 hari**; setelah lewat, BAST wajib ditandatangani agar bisa ditutup (tidak menggantung).
   - Teknisi:
     - Teknisi **internal** login ke portal: menerima SPK, upload foto pekerjaan.
     - Bila dikerjakan **vendor**, NOC yang mencatat dan upload buktinya.
   - Contoh dokumen (SPH, FAB, BA, SPK, BAA, BAST, PKS) akan dikirim user; format PDF mengikuti contoh itu.
   - Wise Managed: **SPH → (bayar OTC) → SPK → (teknisi kerja) → BAA → BAST**.
     Setelah SPH disetujui langsung bayar OTC; SPK dibawa teknisi; BAA terbit setelah pekerjaan teknisi selesai.
3. **Procurement:** permintaan (opsional, bisa dari layanan customer) → PO draft → approval bila > Rp1 jt →
   PDF + email vendor → konfirmasi vendor → penerimaan / BAST vendor → tagihan vendor dicocokkan → pembayaran.
   PO bisa ditautkan ke layanan customer untuk hitung margin.

## Upgrade / downgrade (disetujui)
- FAB hanya sekali saat onboarding (semua kategori). Perubahan layanan **tidak** membuat FAB baru.
- **Wise Cloud:** bebas lewat katalog di portal → order perubahan → approval → pro-rata otomatis di invoice berikutnya.
  Tidak perlu dokumen tambahan.
- **Wise Network (dikonfirmasi, lewat BA — bukan FAB halaman 2):** **BA Perubahan Layanan** otomatis (layanan lama → baru, tanggal efektif, harga baru, biaya
  tambahan bila ada) → TTD customer → NOC eksekusi (SPK bila perlu kerja lapangan) → tagihan baru berlaku.
- **Wise Managed:** pekerjaan baru = SPH baru (**dikonfirmasi**). Order biasanya sekali; repeat order didorong sales.
- **Disetujui:** setelah BAST Managed, **pengingat follow-up** untuk sales (default 3 bulan) agar menanyakan proyek baru.
- Bila data perusahaan berubah (alamat, PIC, NPWP) → customer ajukan perubahan data → diverifikasi Admin.

## Peran backend (tim kecil, fungsi digabung)
Hak akses berbasis fungsi; satu orang bisa memegang beberapa fungsi.

| Fungsi | Direktur | CTO | Manager | Admin | Teknisi |
|---|---|---|---|---|---|
| Sales (prospek, SPH) | ✓ | ✓ | ✓ | | |
| Finance (invoice, verifikasi bayar) | ✓ | ✓ | | ✓ | |
| Procurement (vendor, PO) | ✓ | ✓ | | | |
| NOC (BA, BAA, BAST, layanan) | ✓ | ✓ | ✓ | | |
| Teknisi (SPK, foto pekerjaan) | ✓ | | ✓ | | ✓ |
| Legal (PKS, kontrak) | ✓ | | | ✓ | |
| Admin (undangan, verifikasi KYC) | ✓ | | | ✓ | |
| Pengaturan & user | ✓ | | | | |

Struktur: Direktur → CTO, Manager → (Admin, Teknisi).

## Temuan dari contoh dokumen (16 Des 2026)
Contoh asli tidak disimpan di repo (berisi data customer & rekening); hanya formatnya yang dicatat.

**Keputusan:** tata letak dan penomoran dokumen **dibuat ulang** (desain baru yang seragam untuk semua dokumen),
**tidak mengikuti** format asli. Contoh asli hanya jadi acuan **isi** (field, klausul, syarat & ketentuan).
Penomoran memakai pola portal: `<JENIS>-<ENT|IND>/ATT/<tahun>/<bulan romawi>/<urut 4 digit>`.

**Logo di dokumen mengikuti kategori:** Wise Cloud, Wise Network, Wise Managed (file di `docs/brand/`).
**PO ke vendor** memakai logo perusahaan **Wise "Leading the Future"** (dengan tagline, `wise-tagline-light.png`).
**Jatuh tempo invoice per kategori:** Wise Cloud **7 hari**, Wise Network **17 hari**, Wise Managed **21 hari**
(menggantikan `INVOICE_DUE_DAYS` tunggal; bisa diubah di pengaturan).

**Invoice dipisah per kategori** (default). Bila customer minta digabung (**merge**), invoice gabungan memakai logo
**Wise + tagline** dan jatuh tempo **7 hari**.

**PPN** ditampilkan dengan hitungan DPP: DPP = 11/12 × subtotal, PPN 12% × DPP (sesuai Coretax).

- **Kop surat Wise** (wise.net.id): logo kiri atas, kontak kanan atas (telepon, info@wise.net.id, wise.net.id),
  footer tiga kolom alamat **VOffice** (Kelapa Gading), **Head Office** (Jl. Patriot, Bekasi), **NOC** (Jl. Al-Ikhlas, Bekasi).
- **Invoice**: nomor `INV-26-12-0753` (urut berjalan), tanggal, periode, jatuh tempo **7 hari**; blok Bill To;
  tabel SKU/Deskripsi multi-baris/Qty/Harga/Diskon/Total; Sub Total, Diskon, **PPN 11%**, Grand Total;
  4 syarat & ketentuan; "Approved By … Finance"; info transfer.
  - Enterprise: rekening perusahaan + NPWP. Personal: **Bill To atas nama customer itu sendiri** (nama lengkap,
    alamat, telepon, email), PPN "-", rekening pribadi Direktur. Label "General Receipt" di contoh tidak dipakai.
- **SPH/Quotation**: nomor `SO/63-BORNEO/ATT-26` (urut-kodecustomer/ATT-tahun), Subject, Valid Until (7 hari),
  baris bertipe **OTC/MRC**, Time/Place of delivery + koordinat, 15 syarat & ketentuan (PPN, biaya gedung,
  instalasi 1–60 hari kerja, prabayar tenggang tgl 20, kontrak min. 1 tahun, media fiber, rasio 1:1, SLA 99%,
  monitoring, perangkat milik ISP, berhenti lapor 1 bulan, denda 50% × biaya bulanan × sisa masa), TTD
  Prepared By / Customer / Approved By.
- **Berita Acara Teknis (BAT)** = BAA: nomor `0001/BAT-PROJECT/ATT-24`, merujuk nomor SPH, Customer ID `C2411933`,
  produk, site asal/tujuan, tipe layanan (NEW LINK), interface, media, **tanggal trial**, **tanggal acceptance**,
  **masa layanan**; TTD kedua pihak + cap perusahaan.
- **PO vendor**: kop Wise, nomor `109/PO/DF/2026` (urut/PO/kode kategori/tahun), Kepada + Attn, tabel
  NO/Deskripsi/Qty/Harga/PPN 11%/Total, Time of delivery, Payment, Ordered by / Agreed and confirmed by.
- **FAB = Formulir Berlangganan** (bilingual): No. Form, data penanggung jawab (nama, tgl lahir, gender, jabatan,
  KTP/SIM/paspor, alamat KTP, kota, kode pos, telepon, faks, HP, email), data perusahaan (nama, alamat, kota,
  telepon, NPWP, **jenis usaha**, grup perusahaan, kantor pusat/cabang, website), PIC keuangan (+ alamat
  penagihan) dan PIC teknis; halaman 2 diisi ATT: **New/Upgrade/Downgrade**, layanan, deskripsi, biaya bulanan,
  biaya instalasi, pernyataan/klausul; TTD ATT + customer (**meterai & cap**).
  → Form registrasi portal perlu field tambahan agar FAB terisi lengkap.

## Masih dibutuhkan dari user
- Contoh dokumen: SPH, FAB, BA, SPK, BAA, BAST, PKS, PO vendor (format, kop, posisi TTD & meterai).
- Katalog produk awal per kategori + harga + OTC.
- Data vendor awal (opsional).
- Data customer/layanan lama yang perlu dipindah (bila ada).

## Keputusan
- Domain menyusul.
- **Penomoran:** SPH memakai pola **QUO/ATT** (mengikuti penomoran yang sudah ada); dokumen lain mengikuti pola
  yang sama `<KODE>/ATT/<tahun>/<bulan romawi>/<urut>` kecuali ditentukan lain.
- **SPH:** nilai **< Rp10 jt disetujui CTO**, **≥ Rp10 jt disetujui Direktur**; dokumen SPH ditandatangani **Admin** + customer.
- **PKS:** ditandatangani **Direktur**.
- **Faktur vs non-faktur:**
  - Berfaktur: atas nama PT Arta Teletama Teknologi, dengan NPWP + PPN, rekening perusahaan.
  - **Non-faktur:** entitas perorangan (KTP), **tanpa PPN/faktur pajak**, pembayaran ke **rekening pribadi Direktur**.
    Info rekening disimpan di konfigurasi server (bukan di kode).
  - **Customer personal selalu non-faktur** (tidak bisa memilih berfaktur), pembayaran selalu ke rekening pribadi
    Direktur. Customer enterprise selalu berfaktur. Jadi faktur/non-faktur **ditentukan oleh tipe customer**,
    bukan dipilih per order; urutan `INV-IND/ATT/...` otomatis = non-faktur, tanpa kode tambahan.
- **Pola nomor lama** (dipertahankan): `<JENIS>-<ENT|IND>/ATT/<tahun>/<bulan romawi>/<urut 4 digit>`, urutan terpisah
  per jenis dokumen dan tipe customer, reset tiap bulan. Contoh `INV-IND/ATT/2026/XII/0001`.

## Penandatangan (versi ringkas, satu penandatangan internal per dokumen)
| Dokumen | Pihak Wise Zone | Pihak lain |
|---|---|---|
| SPH / quotation | **Admin** (approval internal di portal tetap CTO < Rp10 jt / Direktur ≥ Rp10 jt) | Customer |
| FAB | CTO | Customer + meterai |
| BA jadwal aktivasi & OTC | CTO | Customer |
| SPK | Manager | Teknisi / vendor (terima tugas di portal) |
| BAA | Manager | Customer |
| BAST | CTO | Customer |
| BA perubahan layanan | CTO (< Rp10 jt) / Direktur (≥ Rp10 jt) | Customer |
| PKS | Direktur | Customer + meterai |
| PO vendor | CTO (≤ Rp1 jt) / Direktur (> Rp1 jt) | Vendor (konfirmasi) |
| Invoice | **Admin, tanda tangan template** (gambar TTD diunggah sekali, otomatis di semua invoice); **enterprise dengan DPP > Rp10 jt wajib meterai**; personal tidak pernah bermeterai | — |

Pembagian: dokumen ke customer & komersial → CTO; dokumen lapangan → Manager; nilai besar & kontrak → Direktur.
Teknisi tidak tanda tangan; bukti kerja berupa foto/laporan di portal.
**Semua dokumen** (SPH, FAB, BA, SPK, BAA, BAST, BA perubahan, PKS, PO, invoice) memakai **tanda tangan template**
penandatangan internal sesuai tabel di atas; tanda tangan basah hanya dari pihak customer/vendor.
Gambar tanda tangan template disimpan privat (bukan di folder publik/GitHub), hanya dipakai saat membuat PDF, dan
hanya bisa diganti oleh pemiliknya / Direktur.

**Meterai:** untuk sekarang **meterai tempel (fisik)** — PDF menyediakan kotak "tempat meterai"; dokumen dicetak,
ditempel meterai, ditandatangani, lalu scan diunggah. **Integrasi e-Meterai** (Peruri/distributor resmi) menyusul;
sistem disiapkan agar bisa beralih tanpa ubah alur.

Perubahan kode yang dibutuhkan: saat ini e-Meterai Rp10.000 dikenakan bila DPP > Rp10 jt **untuk semua tipe customer**
(`src/calc.rs`); harus diubah agar **hanya untuk enterprise**.
