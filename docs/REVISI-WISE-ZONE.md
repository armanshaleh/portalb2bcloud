# Spesifikasi revisi: Wise Zone

Status: **rancangan final, siap dikerjakan bertahap.** Dirangkum dari tanya jawab 15–16 Desember 2026.
Logo: `docs/brand/`. Contoh dokumen asli tidak disimpan di repo (berisi data customer & rekening).

---

## 1. Identitas & ruang lingkup
- Nama aplikasi: **Wise Zone**. Badan hukum tetap **PT Arta Teletama Teknologi** (kode dokumen `ATT`).
- Wise Zone **seluruhnya enterprise**, tiga kategori:
  - **Wise Cloud**: colocation, dedicated server (produk katalog).
  - **Wise Network**: internet fiber optik, bandwidth, IP transit, content.
  - **Wise Managed**: cakupan luas — **jual perangkat** dan semua **pekerjaan fisik** (setup jaringan kantor,
    setup router provider, instalasi, dll.), juga **remote hands** dan **managed service**.
- **Wise Cloud Retail** (hosting, VPS, VPN; tagihan ikut tanggal beli, tanpa pro-rata) ada di **WHMCS**:
  sama sekali terpisah, tanpa tautan/integrasi, masih wacana. Customer retail yang naik ke dedicated/colocation
  = prospek baru di Wise Zone.

## 2. Tampilan (UI/UX)
- Tanpa emoji; ikon garis yang konsisten.
- Gaya **liquid glass**, mode **terang & gelap**, di halaman depan (login/registrasi) dan backend.
- Tombol, form, tabel, status (hover, fokus, loading, kosong) rapi, konsisten, profesional; tidak terlihat
  seperti template AI.
- Logo portal: **Wise Zone** (versi terang & gelap).

## 3. Peran backend (tim kecil, fungsi digabung)
| Fungsi | Direktur | CTO | Manager | Admin | Teknisi |
|---|---|---|---|---|---|
| Sales (prospek, SPH) | ✓ | ✓ | ✓ | | |
| Finance (invoice, verifikasi bayar) | ✓ | ✓ | | ✓ | |
| Procurement (vendor, PO) | ✓ | ✓ | | | |
| NOC (BAA, BAST, layanan) | ✓ | ✓ | ✓ | | |
| Teknisi (SPK, foto pekerjaan) | ✓ | | ✓ | | ✓ |
| Legal (PKS, kontrak) | ✓ | | | ✓ | |
| Admin (undangan, verifikasi KYC) | ✓ | | | ✓ | |
| Pengaturan & user | ✓ | | | | |

Hak akses berbasis fungsi (dicentang per akun), menu menyesuaikan.

## 3b. Struktur menu
### Backend (staff)
| Menu | Isi | Akses |
|---|---|---|
| Ringkasan | Tugas saya: approval, verifikasi dokumen, SPK, tugas suspend, follow-up, angka utama | Semua |
| Sales | Prospek, SPH (buat, approval, kirim), follow-up Managed | Direktur, CTO, Manager |
| Customer | Daftar & detail (profil, PIC, layanan, timeline dokumen, tagihan, janji bayar, catatan), undangan, verifikasi KYC/FAB, perubahan data, arsip | Direktur, Admin (lihat: CTO, Manager) |
| Layanan | Semua layanan per kategori, approval order Cloud, trial berjalan, tugas NOC (suspend / aktif kembali), SPH perubahan layanan | Direktur, CTO, Manager |
| Pekerjaan | SPK, jadwal teknisi, laporan & foto | Direktur, Manager, Teknisi (hanya SPK miliknya) |
| Legal | Semua dokumen (FAB, BAA, BAST, PKS, kontrak lain), verifikasi unggahan | Direktur, Admin |
| Finance | Invoice per kategori & merge, verifikasi bukti bayar, termin, janji bayar, denda | Direktur, CTO, Admin |
| Procurement | Vendor, PO + approval, penerimaan, tagihan vendor | Direktur, CTO |
| Laporan | Pendapatan, tunggakan, CAPEX/OPEX/HPP, margin per layanan, Coretax, Excel | Direktur, CTO (finance: Admin) |
| Produk & harga | Katalog per kategori (MRC/OTC/Biaya Jasa/Harga Perangkat), harga khusus | Direktur, CTO |
| Operasional | Tiket & E-Pass, monitor jaringan, pengumuman | Direktur, CTO, Manager |
| Pengaturan | Pengguna & fungsi, data perusahaan (kop, NPWP, rekening), jatuh tempo, syarat & ketentuan SPH, audit log | Direktur |
| Akun | Profil, tanda tangan template, 2FA, bahasa | Semua |

### Portal customer
| Menu | Isi |
|---|---|
| Ringkasan | Progres alur (SPH → … → PKS), tagihan jatuh tempo, layanan aktif |
| Layanan | Layanan per kategori, detail rack/U/IP/VLAN, order & upgrade Cloud dari katalog |
| Dokumen | SPH, FAB, BAA, BAST, PKS: unduh, unggah TTD (enterprise) / klik Setuju (personal) |
| Tagihan | Invoice, unduh PDF, unggah bukti bayar, riwayat |
| Bantuan | Tiket support, kunjungan DC + E-Pass |
| Info | Status jaringan, pengumuman |
| Akun | Profil perusahaan, PIC, ajukan perubahan data, 2FA, bahasa, notifikasi email |

## 4. Sales & onboarding (semua kategori)
1. Sales buat **prospek**: enterprise = nama PT + email + telepon; personal = nama lengkap + email pribadi + nomor HP
   (telepon wajib).
2. Sales buat **SPH** (quotation). Approval internal: **< Rp10 jt CTO**, **≥ Rp10 jt Direktur**.
   PDF dikirim via email; bisa untuk calon customer yang belum terdaftar.
   Untuk calon customer yang belum terdaftar, blok **Kepada** berisi nama, telepon dan email; alamat,
   ID pelanggan dan NPWP dikosongkan (baru terisi setelah registrasi / diisi staff).
3. Customer setuju (TTD basah, upload) → **link undangan** otomatis.
4. Customer registrasi lengkap + KYC (field mengikuti Formulir Berlangganan).
5. Admin verifikasi KYC → **FAB** otomatis = data registrasi + produk dari SPH → customer TTD + meterai, upload →
   Admin verifikasi → lanjut alur kategori.

## 5. Alur per kategori
**Wise Cloud:** SPH → order → PKS.
- Order disetujui **Direktur, CTO, atau Manager**; tagihan mulai **setelah order**; PKS di akhir sebagai penguat.
- Upgrade/downgrade bebas lewat **katalog** → approval → **pro-rata** otomatis.

**Wise Network:** SPH → FAB → SPK → BAA → trial → BAST → PKS. (**BA dihapus** 17 Des 2026; isinya pindah ke FAB.)
1. **FAB** berisi data pelanggan + produk dari SPH, lokasi & PIC, **jadwal pemasangan yang diminta**, dan **cara bayar OTC** (lunas / termin 50-30-20) yang dipilih pelanggan.
2. OTC ditagih setelah FAB ditandatangani; **SPK terbit setelah OTC lunas** (atau DP 50% bila termin).
3. Teknisi kerja lapangan (kabel, closure, OTB, dll.).
4. **BAA** (= Berita Acara Teknis) setelah pekerjaan selesai; layanan aktif.
5. **Trial 7 hari** (penyesuaian tercatat). Selama trial pelanggan bisa **Setujui BAST** atau **Laporkan Kendala** di portal.
   **BAST otomatis** (keputusan 17 Des 2026): bila sampai akhir trial pelanggan tidak merespons, dianggap setuju dan BAST
   sah otomatis. Laporan kendala membuka tiket dan **menahan** BAST otomatis selama tiket masih terbuka; setelah tiket
   ditutup trial **ditambah 3 hari**. Saat BAST sah otomatis pelanggan menerima email berisi PDF BAST + info tagihan
   mulai; di PDF kolom tanda tangan pelanggan berisi "Disahkan otomatis [tanggal]: masa trial berakhir tanpa keluhan"
   + referensi audit. Kejadian tercatat di Log Audit.
6. **Tagihan langganan mulai setelah BAST**; lalu **PKS** terbit.
- Upgrade/downgrade lewat **SPH baru bertanda "Perubahan layanan"** (lama → baru, tanggal efektif, harga baru); berlaku setelah pelanggan menyetujui SPH (BA ke-2 dihapus).

**Wise Managed:** SPH → bayar **Nilai Proyek** (bukan OTC) → SPK → BAA → BAST. Tanpa FAB dan tanpa BA: **cara bayar dipilih pelanggan saat menyetujui SPH** (lunas / termin 50-30-20 / DP 70% + 30% saat barang dikirim); jenis (barang saja / dengan instalasi) ditentukan di SPH; jadwal pemasangan diisi NOC di SPK.
- Cara tagih produk (diatur per produk di katalog):
  - **Bulanan** (mis. Remote Hands Professional, Managed Service): jadi layanan berulang, ditagih tgl 1 bersama
    invoice Wise Managed (jatuh tempo 21 hari), baris **MRC**.
  - **Per tindakan** (mis. Remote Hands per panggilan): ditagih setelah pekerjaan dilakukan, baris **Biaya Jasa**.
  - **Sekali bayar** (penjualan perangkat, jasa setup/instalasi): lewat SPH dan Nilai Proyek seperti di bawah.
- Termasuk **penjualan perangkat** (disetujui):
  - Barang saja → SPH → bayar → PO ke vendor → kirim barang → **BAST barang** (tanpa SPK/BAA).
  - Barang + pemasangan → alur lengkap (SPH → bayar → SPK → BAA → BAST).
  - Pembayaran: **lunas di awal**, atau **DP 70% lalu pelunasan 30% saat perangkat dikirim**.
  - **Tanpa stok gudang**: perangkat selalu dibeli dari vendor setelah ada order customer (PO ditautkan ke SPH,
    tercatat sebagai HPP, margin per proyek terlihat).
  - Nomor seri & garansi dicatat di BAST.
- Pekerjaan baru = **SPH baru**.
- Setelah BAST: **pengingat follow-up** untuk sales (default 3 bulan) menanyakan proyek baru.

**Istilah baris tagihan:**
| Jenis baris | Label | Dipakai di |
|---|---|---|
| Langganan bulanan | **MRC** | Cloud, Network |
| Biaya pasang langganan | **OTC** | Cloud, Network |
| Pekerjaan jasa | **Biaya Jasa** | Managed |
| Penjualan barang | **Harga Perangkat** | Managed |

Total SPH Managed = **Nilai Proyek**; termin dihitung dari Nilai Proyek.

**Termin (OTC Network & Nilai Proyek Managed) hanya opsi:** default **lunas**; bila customer memilih termin → 3 tahap
**50% DP → 30% setelah BAA → 20% setelah BAST**. Pilihan cara bayar (lunas / termin) **dipilih di FAB** (Network) atau **saat menyetujui SPH** (Managed).
Invoice termin terbit otomatis saat dokumen terkait disetujui.

**Teknisi:** internal login ke portal (terima SPK, upload foto). Bila vendor yang mengerjakan, NOC yang mencatat.

## 6. Tagihan
- **Enterprise selalu berfaktur**: atas nama PT, NPWP, PPN, rekening perusahaan.
- **Personal selalu non-faktur**: Bill To atas nama customer sendiri, tanpa PPN/faktur pajak, pembayaran ke
  **rekening pribadi Direktur** (disimpan di konfigurasi server, bukan di kode).
- PPN tampil dengan hitungan **DPP**: DPP = 11/12 × subtotal, PPN 12% × DPP.
- **Meterai** hanya pada **bukti lunas** (invoice berstatus LUNAS / kuitansi) **enterprise dengan nilai > Rp10 jt**
  (kebijakan perusahaan). Invoice tagihan **tidak** bermeterai. Personal tidak pernah.
  Saat ini **meterai tempel**; integrasi **e-Meterai** menyusul.
- **Customer personal tidak memakai meterai sama sekali** (termasuk FAB dan PKS) **dan tidak perlu tanda tangan
  basah/upload**; persetujuan cukup klik **"Setuju"** di portal (disetujui). PDF mencantumkan "Disetujui secara
  elektronik oleh [nama] pada [tanggal]"; portal mencatat akun & waktu.
- **Tagihan langganan terbit tiap tanggal 1** (prabayar). Bulan pertama digabung: contoh aktif 15 Nov → invoice
  1 Des berisi pro-rata 15–30 Nov + Desember penuh (1–31 Des). Tanggal aktif: Cloud setelah order, Network setelah BAST.
- **Denda putus kontrak dihitung otomatis** saat layanan diterminasi sebelum masa kontrak habis:
  50% × biaya bulanan × sisa bulan kontrak → draft invoice denda untuk disetujui.
- **Suspend**: layanan dimatikan manual oleh NOC (tidak ada integrasi ke perangkat). Portal hanya menandai
  tunggakan, mengirim pengingat, dan membuat **tugas "perlu suspend"** untuk NOC; status berubah setelah NOC
  konfirmasi.
  **Aturan:** suspend bila **3 bulan tagihan belum dibayar** dan tidak ada itikad baik/konfirmasi bayar.
  Contoh: Agustus–Oktober belum bayar → di November ketiganya harus lunas; kalau tidak → tugas "perlu suspend".
  Staff bisa mencatat **janji bayar** (dengan tanggal) yang menunda tugas suspend sampai tanggal itu.
- **Jatuh tempo:** Wise Cloud **7 hari**, Wise Network **14 hari**, Wise Managed **21 hari** (bisa diubah).
- Invoice **dipisah per kategori**; bila customer minta **merge** → logo Wise + tagline, jatuh tempo **7 hari**.

## 7. Procurement
- Pembelian: sewa rack, perangkat, bandwidth, dark fiber.
- Alur: PO draft (bisa ditautkan ke layanan customer untuk margin) → approval → **PDF + email ke vendor** →
  konfirmasi vendor → penerimaan / BAST vendor → tagihan vendor dicocokkan → pembayaran dicatat.
- Approval PO: **≤ Rp1 jt CTO**, **> Rp1 jt Direktur**.
- **Laporan beban CAPEX / OPEX** (diminta user). Usulan klasifikasi per baris PO:
  - **CAPEX**: perangkat yang dipakai sendiri (router, switch, server milik ATT, OTB, closure terpasang).
  - **OPEX**: biaya berulang (sewa rack, bandwidth/IP transit, dark fiber bulanan, listrik, maintenance).
  - **HPP**: barang yang dijual lagi ke customer (penjualan perangkat Wise Managed).
  - Laporan per bulan/tahun, per kategori layanan, per vendor; komitmen OPEX bulanan berjalan + proyeksi;
    margin per layanan (pendapatan − OPEX/HPP terkait).
  - Daftar aset CAPEX (nomor seri, lokasi, nilai, umur ekonomis, penyusutan): **nanti**, bukan tahap awal.

## 8. Dokumen
- Tata letak & penomoran **dibuat ulang** (seragam), contoh asli hanya acuan isi.
- Nomor: `<JENIS>-<ENT|IND>/ATT/<tahun 2 digit>/<bulan romawi>/<urut 4 digit>` (mis. `INV-ENT/ATT/26/XII/0001`), urut terpisah per jenis & tipe customer,
  reset bulanan.
- Dokumen dibuat **otomatis dari data customer terverifikasi**; PDF → TTD basah customer/vendor → scan diunggah →
  diverifikasi; langkah berikutnya terbuka setelah verifikasi.
- Scan dokumen bertanda tangan bisa diunggah **oleh customer sendiri atau dibantu staff (sales, admin, NOC)** atas
  nama customer; portal mencatat siapa yang mengunggah dan kapan.
- Dokumen selalu di kertas putih → hanya logo versi terang yang dipakai di PDF; logo gelap hanya untuk portal (Wise Zone).
- **Logo:** dokumen customer sesuai kategori (Wise Cloud / Wise Network / Wise Managed); **PO vendor** & invoice
  merge pakai **Wise + tagline**.
- **Tanda tangan internal memakai template** (gambar TTD diunggah sekali, privat), tercetak hanya setelah
  dokumen disetujui.

| Dokumen | Penandatangan internal | Pihak lain |
|---|---|---|
| SPH / quotation | Admin (approval: CTO < Rp10 jt / Direktur ≥ Rp10 jt) | Customer |
| FAB | CTO | Customer + meterai |
| SPK | Manager | Teknisi / vendor |
| BAA | Manager | Customer |
| BAST | CTO | Customer |
| SPH perubahan layanan | CTO < Rp10 jt / Direktur ≥ Rp10 jt | Customer |
| PKS | Direktur | Customer + meterai |
| PO vendor | CTO ≤ Rp1 jt / Direktur > Rp1 jt | Vendor |
| Invoice | Admin | — |

Isi acuan dari contoh: Formulir Berlangganan bilingual (data penanggung jawab, perusahaan, jenis usaha, PIC
keuangan & teknis, klausul), SPH dengan baris OTC/MRC + 15 syarat & ketentuan, Berita Acara Teknis (tanggal
trial, acceptance, masa layanan), PO vendor (Kepada/Attn, Time of delivery, Payment). Kop: VOffice Kelapa
Gading, Head Office Jl. Patriot Bekasi, NOC Jl. Al-Ikhlas Bekasi.

## 8b. Customer ID
**`ENT-0001`** (enterprise) dan **`IND-0001`** (personal), urut berjalan (tidak reset per tahun), tercantum di semua
dokumen. Menggantikan `ENT-26-00001`.

## 9. Urutan pengerjaan
1. ✅ Rebranding Wise Zone + perombakan UI (selesai 16 Des 2026): logo terang/gelap, font Plus Jakarta Sans,
   ikon garis (Tabler) menggantikan emoji, liquid glass terang/gelap (ikut OS bila belum dipilih), menu akun &
   notifikasi di topbar, menu mobile, dialog konfirmasi, label status kalimat biasa.
2. ✅ Kategori Cloud/Network/Managed, aturan faktur/non-faktur, meterai, jatuh tempo per kategori (selesai 16 Des 2026):
   kategori di produk, layanan & tagihan; jenis baris MRC/OTC/Biaya Jasa/Harga Perangkat; invoice terbit tgl 1
   (pro-rata sisa bulan + bulan berjalan), dipisah per kategori atau digabung per customer; jatuh tempo bawaan
   Cloud 7 / Network 14 / Managed 21 / gabungan 7 hari; meterai hanya di bukti lunas enterprise > Rp10 jt; PDF baru
   dengan logo per kategori, DPP/PPN untuk enterprise, rekening pribadi untuk personal; ID pelanggan ENT-0001.
   Tambahan: kop dokumen mengikuti KOP Surat asli (logo kiri, kontak + ikon kanan, 3 kantor bergaris pemisah,
   ornamen kanan bawah); kontak, NPWP, kantor, rekening dan jatuh tempo diatur superuser di menu **Pengaturan**
   (env hanya nilai awal).
3. ✅ Sales: prospek, SPH (approval, PDF, email), undangan (selesai 16 Des 2026):
   menu **Sales** (prospek: nama + email + telepon; status Aktif → Diundang → Terdaftar / Batal);
   quotation untuk pelanggan maupun prospek, baris dari katalog; approval < Rp10 jt CTO (role admin),
   ≥ Rp10 jt Direktur (superuser) — role lengkap menyusul di tahap 4; kirim quotation via email (PDF + link
   pribadi `/q/…`); customer setuju lewat link / portal (personal: tombol Setuju, enterprise: unggah scan bertanda
   tangan & cap) atau staff mencatat persetujuan; prospek otomatis dapat undangan, data & quotation pindah ke
   pelanggan setelah registrasi. Pengingat follow-up Managed 3 bulan setelah BAST menunggu BAST (tahap 4).
4. Alur dokumen & legal: FAB, BA, SPK (login teknisi + foto), BAA, trial, BAST, PKS, termin OTC, BA perubahan.
   - ✅ 4a Role (selesai 16 Des 2026): Direktur, CTO, Manager, Admin, Teknisi; satu akun boleh beberapa role
     (akses digabung). Migrasi: superuser → Direktur, admin → CTO, operator → Manager. Akun staff dikelola
     Direktur & CTO (CTO tidak bisa memberi role Direktur; minimal satu Direktur aktif). Approval SPH & invoice:
     < Rp10 jt CTO, ≥ Rp10 jt Direktur. Sales hanya melihat quotation; invoice untuk finance (Direktur/CTO/Admin).
   - 4b-1 ✅ mesin dokumen layanan + FAB (Formulir Berlangganan): otomatis saat quotation Network diterima & pelanggan terverifikasi; pelanggan/staf isi lokasi instalasi + PIC; approval CTO/Direktur; PDF; ENT upload scan TTD basah + meterai, IND klik Setuju; nomor FAB-ENT/ATT/26/XII/0001.
   - 4b-2 ✅ Berita Acara (BA) + SPK: BA otomatis dibuat (draft) saat FAB ditandatangani; staf isi jadwal instalasi, tanggal bayar OTC, termin (lunas / 50-50 / persen bebas, jarak hari); approval CTO/Direktur; pelanggan tanda tangan seperti FAB; setelah BA ditandatangani invoice OTC dibuat per termin (menunggu approval di Tagihan). SPK diterbitkan NOC/Manager dari BA yang sudah ditandatangani → teknisi (bisa lebih dari satu) atau vendor; status Ditugaskan → Berangkat → Di lokasi → Selesai; minimal 3 foto; catatan, SN & IP perangkat; teknisi hanya melihat SPK miliknya tanpa harga; nomor SPK/ATT/26/XII/0001; PDF SPK.
   - 4b-3 ✅ BAA (otomatis setelah SPK selesai; approval Manager/CTO/Direktur; layanan aktif, tagihan belum jalan), trial 7 hari (Network; tanggal akhir dicatat, BAST baru bisa diajukan setelah trial — approver bisa menutup lebih awal, tercatat di audit), BAST (approval CTO/Direktur; tagihan bulanan mulai dari tanggal BAST), PKS (masa kontrak & tanggal mulai; approval Direktur saja; meterai untuk ENT; kontrak tercatat di layanan). Termin standar 50% DP → 30% setelah BAA → 20% setelah BAST (invoice terbit otomatis di tiap tahap); SPK baru bisa diterbitkan setelah invoice pertama lunas (CTO/Direktur bisa override, tercatat).
   - 4c ✅ Wise Cloud: quotation diterima → order (layanan menunggu approval Direktur/CTO/Manager; OTC ikut invoice pertama sebagai setup fee) → setelah diaktifkan PKS terbit. Wise Managed: quotation diterima → BA proyek (Nilai Proyek; lunas / termin 50-30-20 / DP 70% + 30% saat barang dikirim; pilihan dengan instalasi atau barang saja) → SPK → BAA → BAST (nomor seri & garansi); barang saja langsung ke BAST.
   - 4d ✅ Template tanda tangan: tiap staf mengunggah PNG di Akun saya (privat, hanya pemiliknya yang bisa melihat); dicetak di PDF hanya setelah dokumen disetujui olehnya (FAB/BA/BAST: CTO, BAA: Manager, PKS: Direktur, SPK: penerbit). Personal: PDF mencantumkan "Disetujui secara elektronik oleh [nama] pada [tanggal]".
   - 4e ✅ Janji bayar (finance, maks 90 hari ke depan) menunda tugas suspend; tugas "perlu suspend" untuk NOC bila 3 bulan tagihan belum dibayar tanpa janji bayar (NOC mematikan di perangkat lalu konfirmasi); denda putus kontrak otomatis saat layanan diterminasi sebelum kontrak berakhir (50% × MRC × sisa bulan, bulan berjalan dihitung) sebagai draft invoice; follow-up sales 3 bulan setelah BAST Managed. **Lifecycle lama tidak lagi men-suspend/menerminasi otomatis** (H+7/H+30 kini hanya pengingat), sesuai aturan suspend manual.
   - ✅ BA ke-2 (perubahan layanan): dibuat dari layanan aktif atau dari quotation yang ditandai "perubahan layanan"; isi lama → baru, harga bulanan baru, tanggal efektif, biaya sekali opsional (lunas/termin). Upgrade bisa langsung (selisih periode yang sudah ditagih dibuat invoice pro-rata), downgrade paling cepat tanggal 1 bulan depan (dijadwalkan di layanan, berlaku otomatis). Tanpa SPK/BAA. Approval CTO < Rp10 jt / Direktur ≥ Rp10 jt (harga bulanan baru + biaya sekali).
5. ✅ Procurement (selesai 16 Des 2026): vendor (kode VND-0001, PKP, rekening, termin), PO (nomor PO/ATT/26/XII/0001) dengan baris CAPEX / OPEX (bisa bulanan) / HPP, tertaut ke quotation customer (margin HPP) atau layanan (margin OPEX); approval ≤ Rp1 jt CTO, > Rp1 jt Direktur; PDF (logo Wise + tagline, kop email procurement, TTD approver) + email ke vendor dari mailbox procurement; konfirmasi vendor → penerimaan/BAST vendor → invoice vendor dicocokkan (selisih wajib dijelaskan) → pembayaran dicatat, semua dengan lampiran dan audit. Laporan biaya per bulan/vendor/lini layanan, komitmen OPEX bulanan + proyeksi 12 bulan, margin per proyek & per layanan. Daftar aset CAPEX menyusul.
5. Procurement: vendor, PO + approval, PDF + email, penerimaan, tagihan vendor, laporan CAPEX/OPEX/HPP.
6. Berikutnya (setelah semua di atas): **integrasi WhatsApp** (notifikasi) dan **e-Meterai**.

## Revisi tampilan (dikumpulkan setelah tahap 1)
1. ✅ **Lebar konten**: di layar lebar konten berhenti di 1200 px sehingga ada ruang kosong besar di kanan, sementara
   topbar memanjang penuh. Konten harus mengisi lebar yang sama dengan topbar (rata kiri-kanan); halaman
   form/daftar memakai grid yang ikut melebar, dan teks panjang tetap dibatasi agar nyaman dibaca.
2. ✅ **Dropdown pilihan (select)**: menu bawaan macOS muncul menumpuk di atas kolom dan posisinya berpindah sesuai
   pilihan yang aktif, sehingga menutupi isian lain. Ganti dengan dropdown buatan sendiri di **semua** pilihan:
   selalu terbuka tepat di bawah kolom (atau di atas bila ruang bawah tidak cukup), lebar sama dengan kolom, gaya
   sama di terang/gelap, bisa dipakai dengan keyboard (panah, Enter, Esc, ketik huruf), dan tetap mengirim nilai
   lewat `<select>` asli (tanpa JavaScript tetap berfungsi). Pilihan panjang bisa dicari.

> **Migrasi Svelte (17 Des 2026):** backend Rust masih punya BA (4b-2) dan BA ke-2. Di Svelte: BA dihapus untuk Network & Managed; isi jadwal + cara bayar pindah ke FAB (Network) / persetujuan SPH (Managed); perubahan layanan lewat SPH bertanda "Perubahan layanan".

## 10. Masih dibutuhkan
- Data: **mulai dari nol** (tidak ada impor customer lama). **Katalog produk diinput sendiri** di portal.
- Domain portal (menyusul; hanya untuk alamat portal, link email/undangan/SPH dan pengirim email — bukan untuk dokumen).
