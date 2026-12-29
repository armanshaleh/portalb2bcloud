//! Isi Formulir Berlangganan (SOF) menurut mockup 28 Des 2026. Semua nilai berasal dari data pelanggan,
//! produk, dan penawaran; yang belum diisi dicetak "—".

use chrono::{Datelike, Duration, Months, NaiveDate};
use rust_decimal::Decimal;

use crate::calc::{self, Line};
use crate::error::AppResult;
use crate::AppState;

use super::billing_pdf::{bi, halves, BillBox, SofBlock, SofItem};
use super::shared::BillingItem;
use super::docs::{fab_variant, sla_for, ServiceDoc};

const MONTHS_ID: [&str; 12] = ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];
const MONTHS_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

fn short(d: NaiveDate, en: bool) -> String {
    let m = if en { MONTHS_EN } else { MONTHS_ID };
    format!("{} {}", d.day(), m[d.month0() as usize].chars().take(3).collect::<String>())
}
fn long_bi(d: NaiveDate) -> String {
    bi(&format!("{} {} {}", d.day(), &MONTHS_ID[d.month0() as usize][..3], d.year()), &format!("{} {} {}", d.day(), &MONTHS_EN[d.month0() as usize][..3], d.year()))
}
fn month_bi(d: NaiveDate) -> (String, String) {
    (format!("{} {}", MONTHS_ID[d.month0() as usize], d.year()), format!("{} {}", MONTHS_EN[d.month0() as usize], d.year()))
}
fn dash(v: impl AsRef<str>) -> String {
    let v = v.as_ref().trim();
    if v.is_empty() { "—".into() } else { v.replace('\n', ", ") }
}
fn pair(id: &str, en: &str, v: impl Into<String>) -> (String, String) {
    (bi(id, en), v.into())
}

/// Tanggal tagihan pertama (tanggal 1) dan sisa hari bulan mulai yang dihitung prorata.
pub fn first_invoice(start: NaiveDate) -> (NaiveDate, Option<(i64, i64)>) {
    if start.day() == 1 {
        return (start, None);
    }
    let first = start.with_day(1).unwrap_or(start);
    let next = first + Months::new(1);
    let days = (next - first).num_days();
    (next, Some((days - i64::from(start.day()) + 1, days)))
}

pub struct Sof {
    pub summary: Option<(Vec<(String, String)>, (String, String))>,
    pub blocks: Vec<SofBlock>,
}

#[derive(sqlx::FromRow, Default)]
struct Customer {
    customer_code: String,
    company_name: Option<String>,
    full_name: Option<String>,
    npwp_number: Option<String>,
    nib_number: Option<String>,
    kemenkumham_sk: Option<String>,
    kemenkumham_sk_date: Option<NaiveDate>,
    director_name: Option<String>,
    director_ktp_number: Option<String>,
    ktp_number: Option<String>,
    director_birth_place: Option<String>,
    director_birth_date: Option<NaiveDate>,
    director_ktp_address: Option<String>,
    director_position: Option<String>,
    director_phone: Option<String>,
    director_email: Option<String>,
    address: Option<String>,
    phone: Option<String>,
    verified_email: String,
    city: Option<String>,
    province: Option<String>,
    postal_code: Option<String>,
    business_type: Option<String>,
    billing_address: Option<String>,
    website: Option<String>,
    akta_pendirian_no: Option<String>,
    akta_pendirian_date: Option<NaiveDate>,
    akta_pendirian_notary: Option<String>,
    akta_perubahan_no: Option<String>,
    akta_perubahan_date: Option<NaiveDate>,
    akta_perubahan_notary: Option<String>,
    no_akta_perubahan: Option<bool>,
}

/// Data produk di balik satu baris penawaran.
#[derive(sqlx::FromRow, Default, Clone)]
struct Product {
    code: Option<String>,
    description: Option<String>,
    category: Option<String>,
    location: Option<String>,
    power_amp: Option<i16>,
    excess_code: Option<String>,
    excess_name: Option<String>,
    excess_price: Option<i64>,
    excess_description: Option<String>,
    uom: Option<String>,
}

#[derive(sqlx::FromRow, Default)]
struct Quote {
    install_days: Option<i16>,
    work_months: Option<i16>,
    install_date: Option<NaiveDate>,
    bill_period: Option<String>,
}

fn bullets(description: &str) -> Vec<String> {
    description.lines().map(|l| l.trim().trim_start_matches(['•', '-', '*']).trim().to_string()).filter(|l| !l.is_empty()).collect()
}

pub async fn content(state: &AppState, doc: &ServiceDoc, items: &[BillingItem], ent: bool) -> AppResult<Sof> {
    let money = crate::render::format_idr;
    let variant = fab_variant(state, doc.service_line.as_deref(), items).await?;
    let project = doc.field("flow") == "PROJECT";
    let partnership = doc.field("flow") == "PARTNERSHIP";
    let subscription = variant == "MANAGED" && !project;
    let transit = variant == "TRANSIT";
    let network = matches!(variant, "NETWORK" | "TRANSIT") && !partnership;
    let cloud = variant == "CLOUD";
    // Bandwidth internet diserahkan di titik interkoneksi, seperti transit: tanpa titik terminasi di lokasi pelanggan.
    let mrc_names: Vec<&str> = items.iter().filter(|i| i.line_kind == "MRC").map(|i| i.description.as_str()).collect();
    let bandwidth = network && !transit && !super::billing_pdf::is_fiber(&state.db, &mrc_names).await?;
    let c: Customer = sqlx::query_as(
        "SELECT customer_code, company_name, full_name, npwp_number, nib_number, kemenkumham_sk, kemenkumham_sk_date, director_name, director_ktp_number,
                ktp_number, director_birth_place, director_birth_date, director_ktp_address, director_position, director_phone, director_email,
                address, phone, verified_email, city, province, postal_code, business_type, billing_address, website,
                akta_pendirian_no, akta_pendirian_date, akta_pendirian_notary, akta_perubahan_no, akta_perubahan_date, akta_perubahan_notary, no_akta_perubahan
         FROM customers WHERE id = $1",
    )
    .bind(doc.customer_id)
    .fetch_one(&state.db)
    .await?;
    let o = |v: &Option<String>| v.clone().unwrap_or_default();
    let quote: Quote = match doc.quotation_id {
        Some(q) => sqlx::query_as("SELECT install_days, work_months, install_date, bill_period FROM billing_documents WHERE id = $1").bind(q).fetch_optional(&state.db).await?.unwrap_or_default(),
        None => Quote::default(),
    };
    let products: Vec<Product> = match doc.quotation_id {
        Some(q) => sqlx::query_as(
            "SELECT p.code, p.description, p.category, p.location, p.power_amp, x.code AS excess_code, x.name AS excess_name, x.unit_price AS excess_price, x.description AS excess_description, p.uom
             FROM billing_items i
             LEFT JOIN LATERAL (SELECT pr.code, pr.description, pc.name AS category, pr.location, pr.power_amp, pr.excess_product_id, pr.uom
                                FROM products pr LEFT JOIN product_categories pc ON pc.id = pr.category_id
                                WHERE lower(pr.name) = lower(i.description) ORDER BY pr.is_active DESC LIMIT 1) p ON true
             LEFT JOIN products x ON x.id = p.excess_product_id
             WHERE i.document_id = $1 ORDER BY i.sort_order",
        )
        .bind(q)
        .fetch_all(&state.db)
        .await?,
        None => Vec::new(),
    };
    let product = |k: usize| products.get(k).cloned().unwrap_or_default();
    let manager = super::cert_docs::account_manager(state, "service_docs", doc.id).await?;
    let line_name = match variant {
        "CLOUD" => "Wise Cloud",
        "MANAGED" => "Wise Managed",
        _ => "Wise Network",
    };
    let company = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
    let summary = super::cert_docs::summary(&c.customer_code, line_name, (bi("Jenis Pesanan", "Order Type"), bi("Baru", "New")), manager);
    let mut b: Vec<SofBlock> = Vec::new();
    let mut n = 0;
    let bar = |b: &mut Vec<SofBlock>, n: &mut i32, id: &str, en: &str, hint: Option<String>| {
        *n += 1;
        b.push(SofBlock::Bar(bi(&format!("{n}. {id}"), &format!("{n}. {en}")), hint));
    };

    // ── Penanggung jawab / Data pelanggan
    let birth = [o(&c.director_birth_place), c.director_birth_date.map(long_bi).unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
    let (id_no, name, mobile, email) = if ent {
        (o(&c.director_ktp_number), o(&c.director_name), o(&c.director_phone), o(&c.director_email))
    } else {
        (o(&c.ktp_number), o(&c.full_name), o(&c.phone), c.verified_email.clone())
    };
    let pic = (name.clone(), email.clone(), crate::util::intl_phone(&mobile));
    let id_address = if ent { o(&c.director_ktp_address) } else if o(&c.director_ktp_address).is_empty() { o(&c.address) } else { o(&c.director_ktp_address) };
    if ent {
        bar(&mut b, &mut n, "Penanggung jawab", "Person in charge", Some(bi("(pihak yang berwenang menandatangani · sesuai KTP)", "(authorised signatory · as per ID card)")));
    } else {
        bar(&mut b, &mut n, "Data pelanggan", "Customer data", Some(bi("(sesuai KTP)", "(as per ID card)")));
    }
    // Kiri identitas sesuai KTP, kanan jabatan dan kontak, supaya kedua kolom sama tinggi.
    let left = vec![
        pair("NIK / No. Paspor", "ID / Passport No.", dash(id_no)),
        pair("Nama Lengkap", "Full Name", dash(name)),
        pair("Tempat, Tgl Lahir", "Place, Date of Birth", dash(birth)),
        pair("Alamat sesuai KTP", "ID Card Address", dash(id_address)),
    ];
    let mut right = Vec::new();
    if ent {
        right.push(pair("Jabatan", "Position", dash(o(&c.director_position))));
    } else {
        // Perorangan: orang di KTP otomatis pemilik; nama merek hanya tampil bila diisi.
        let brand: Option<String> = sqlx::query_scalar("SELECT NULLIF(brand_name, '') FROM customers WHERE id = $1").bind(doc.customer_id).fetch_one(&state.db).await?;
        if let Some(brand) = brand {
            right.push(pair("Nama Merek", "Brand Name", brand));
        }
        right.push(pair("Jabatan", "Position", bi("Pemilik", "Owner")));
    }
    right.push(pair("Seluler", "Mobile", dash(crate::util::intl_phone(&mobile))));
    right.push(("Email".into(), dash(email)));
    b.push(SofBlock::Cols(left, right));

    // ── Informasi perusahaan
    if ent {
        bar(&mut b, &mut n, "Informasi perusahaan", "Company information", None);
        let deed = |no: &Option<String>, d: Option<NaiveDate>, notary: &Option<String>| {
            let mut parts = Vec::new();
            if let Some(no) = no.clone().filter(|s| !s.is_empty()) {
                parts.push(format!("No. {no}"));
            }
            if let Some(d) = d {
                parts.push(long_bi(d));
            }
            if let Some(x) = notary.clone().filter(|s| !s.is_empty()) {
                parts.push(format!("{} {x}", bi("Notaris", "Notary")));
            }
            dash(parts.join(" · "))
        };
        let address = [o(&c.address).replace('\n', ", "), o(&c.city), o(&c.province), o(&c.postal_code)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        let sk = [o(&c.kemenkumham_sk), c.kemenkumham_sk_date.map(long_bi).unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        b.push(SofBlock::Cols(
            vec![
                pair("Nama Perusahaan", "Company Name", dash(o(&c.company_name))),
                ("NPWP".into(), dash(o(&c.npwp_number))),
                ("NIB".into(), dash(o(&c.nib_number))),
                pair("Jenis Usaha", "Business Type", dash(o(&c.business_type))),
                pair("Telepon", "Telephone", dash(crate::util::intl_phone(&o(&c.phone)))),
                pair("Situs Web", "Website", dash(o(&c.website))),
            ],
            vec![
                pair("Alamat", "Address", dash(address)),
                pair("Akta Pendirian", "Deed of Establishment", deed(&c.akta_pendirian_no, c.akta_pendirian_date, &c.akta_pendirian_notary)),
                pair("Akta Perubahan", "Latest Amendment", if c.no_akta_perubahan.unwrap_or(false) { "—".into() } else { deed(&c.akta_perubahan_no, c.akta_perubahan_date, &c.akta_perubahan_notary) }),
                pair("SK Kemenkumham", "Ministry of Law Decree", dash(sk)),
            ],
        ));
    }

    // ── Kontak pelanggan: empat blok selalu tampil, yang kosong "—".
    bar(&mut b, &mut n, "Kontak pelanggan", "Customer contacts", None);
    let contacts: Vec<(String, String, String, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT contact_type::text, name, email, phone, position FROM customer_contacts WHERE customer_id = $1").bind(doc.customer_id).fetch_all(&state.db).await?;
    let block = |kind: &str| {
        let c = contacts.iter().find(|c| c.0 == kind);
        // Kontak yang datanya sama dengan penanggung jawab tidak dicetak ulang.
        if c.is_some_and(|c| c.1 == pic.0 && c.2.eq_ignore_ascii_case(&pic.1) && crate::util::intl_phone(c.3.as_deref().unwrap_or_default()) == pic.2) {
            return vec![pair("Kontak", "Contact", bi("Sama dengan penanggung jawab", "Same as the person in charge"))];
        }
        let mut rows = vec![pair("Nama", "Name", dash(c.map(|c| c.1.clone()).unwrap_or_default()))];
        if ent {
            rows.push(pair("Jabatan", "Position", dash(c.and_then(|c| c.4.clone()).unwrap_or_default())));
        }
        rows.extend([
            pair("Seluler", "Mobile", dash(crate::util::intl_phone(&c.and_then(|c| c.3.clone()).unwrap_or_default()))),
            ("Email".into(), dash(c.map(|c| c.2.clone()).unwrap_or_default())),
        ]);
        rows
    };
    for ((k1, t1), (k2, t2)) in [
        (("BILLING", bi("Keuangan / Penagihan", "Finance / Billing")), ("ADMIN", bi("Administrasi", "Administration"))),
        (("LEGAL", "Legal".to_string()), ("TECHNICAL", bi("Teknis", "Technical"))),
    ] {
        b.push(SofBlock::Sub2(t1, t2));
        b.push(SofBlock::Cols(block(k1), block(k2)));
    }
    if !o(&c.billing_address).is_empty() && o(&c.billing_address).trim() != o(&c.address).trim() {
        b.push(SofBlock::Wide(vec![pair("Alamat Penagihan", "Billing Address", dash(o(&c.billing_address)))]));
    }

    // ── Kelengkapan dokumen
    let docs: Vec<String> = sqlx::query_scalar("SELECT doc_type::text FROM legal_documents WHERE customer_id = $1 AND status <> 'REJECTED'").bind(doc.customer_id).fetch_all(&state.db).await?;
    let has = |k: &str| docs.iter().any(|d| d == k);
    bar(&mut b, &mut n, "Kelengkapan dokumen", "Supporting documents", Some(bi("(diunggah saat pendaftaran akun)", "(uploaded at account registration)")));
    b.push(SofBlock::Checks(if ent {
        vec![
            (bi("KTP penanggung jawab", "ID card of signatory"), has("KTP_DIRECTOR") || has("KTP")),
            (bi("NPWP perusahaan", "Company tax ID (NPWP)"), has("NPWP")),
            (bi("Akta pendirian", "Deed of establishment"), has("AKTA")),
            (bi("Akta perubahan terakhir", "Latest deed of amendment"), has("AKTA") && !c.no_akta_perubahan.unwrap_or(false)),
            (bi("SK Kemenkumham", "Ministry of Law Decree"), has("SK_KEMENKUMHAM")),
            ("NIB".into(), has("NIB")),
        ]
    } else {
        vec![("KTP".into(), has("KTP"))]
    }));

    // ── Biaya layanan
    let rows = |mrc: bool| -> Vec<SofItem> {
        items
            .iter()
            .enumerate()
            .filter(|(_, i)| (i.line_kind == "MRC") == mrc)
            .map(|(k, i)| {
                let p = product(k);
                let sku = p.code.clone().unwrap_or_else(|| if mrc { "MRC".into() } else { "NRC".into() });
                SofItem { name: i.description.clone(), meta: format!("{sku} · {} {} × {}", i.quantity.normalize(), p.uom.clone().unwrap_or_else(|| "unit".into()), money(i.unit_price)), bullets: if !mrc && !project { Vec::new() } else { bullets(&p.description.unwrap_or_default()) }, amount: i.amount }
            })
            .collect()
    };
    let otc_rows = rows(false);
    let mrc_rows = rows(true);
    let nrc: i64 = otc_rows.iter().map(|r| r.amount).sum();
    let mrc: i64 = mrc_rows.iter().map(|r| r.amount).sum();
    bar(&mut b, &mut n, "Biaya layanan", "Service fees", None);
    if project {
        b.push(SofBlock::Sub(bi("NRC (sekali bayar)", "NRC (one-time)"), Some(bi("nilai proyek, dibayar sesuai termin", "project value, paid per instalment"))));
        b.push(SofBlock::Items(otc_rows));
        b.push(SofBlock::Items(vec![SofItem { name: bi("Nilai proyek (belum termasuk PPN)", "Project value (excluding VAT)"), meta: String::new(), bullets: Vec::new(), amount: nrc }]));
    } else {
        if nrc > 0 {
            let hint = if doc.field("otc_terms") == "DP70" { bi("70% sebelum instalasi, 30% setelah SHC", "70% before installation, 30% after SHC") } else if doc.field("otc_terms") == "STAGED" { bi("dibayar sesuai termin", "paid per instalment") } else if cloud { bi("ditagih setelah formulir ditandatangani, sebelum instalasi", "billed after signing, before installation") } else { bi("dibayar di awal, sebelum instalasi dimulai", "paid up front, before installation") };
            b.push(SofBlock::Sub(bi("NRC (sekali bayar)", "NRC (one-time)"), Some(hint)));
            b.push(SofBlock::Items(otc_rows));
        }
        let hint = if subscription { bi("dibayar rutin setiap bulan", "paid every month") } else { bi("dibayar rutin selama masa kontrak", "paid for the contract term") };
        b.push(SofBlock::Sub(bi("MRC (bulanan)", "MRC (monthly)"), Some(hint)));
        b.push(SofBlock::Items(mrc_rows));
    }

    let months: i64 = if quote.bill_period.as_deref() == Some("QUARTERLY") { 3 } else { 1 };
    // ── Biaya lainnya: daya tambahan colocation, mengikuti produk.
    let colo = cloud && items.iter().any(|i| i.description.to_lowercase().contains("colocation"));
    if colo {
        if let Some((p, price, x_name)) = products.iter().find_map(|p| Some((p, p.excess_price?, p.excess_name.clone()?))) {
            bar(&mut b, &mut n, "Biaya lainnya", "Other fees", None);
            let mut points = bullets(&p.excess_description.clone().unwrap_or_default());
            let rack = items.iter().any(|i| i.description.to_lowercase().contains("rack"));
            if let Some(a) = p.power_amp {
                let vat = if ent { bi(", belum termasuk PPN", ", excluding VAT") } else { String::new() };
                points.push(bi(
                    &format!("Berlaku untuk pemakaian di atas {a} A per {}{}", if rack { "rak" } else { "perangkat" }, halves(&vat).0),
                    &format!("Applies to usage above {a} A per {}{}", if rack { "rack" } else { "device" }, halves(&vat).1),
                ));
            }
            points.push(bi(
                "Dihitung dari pemakaian tertinggi setiap bulan yang tercatat di data center, ditagihkan mengikuti periode tagihan melalui faktur tagihan terpisah",
                "Based on the monthly peak usage recorded by the data center, billed per billing period on a separate invoice",
            ));
            b.push(SofBlock::Items(vec![SofItem { name: x_name, meta: format!("{} · 1 A × {}", p.excess_code.clone().unwrap_or_default(), money(price)), bullets: points, amount: price }]));
        }
    }

    // ── Penagihan (simulasi dari jadwal instalasi)
    let today = super::staff::local_today(state);
    let planned = NaiveDate::parse_from_str(&doc.field("install_date"), "%Y-%m-%d").ok().or(quote.install_date);
    let start = planned.unwrap_or(today + Duration::days(14));
    let due = company.due_days(doc.service_line.as_deref());
    let bill = |rows: Vec<(String, i64)>| -> (Vec<(String, i64)>, i64) {
        let base: i64 = rows.iter().map(|r| r.1).sum();
        let mut out = rows;
        let mut total = base;
        if ent {
            let t = calc::compute_totals(&[Line { description: String::new(), quantity: Decimal::ONE, unit_price: base }], true);
            out.push(("DPP (11/12)".into(), t.dpp));
            out.push(("PPN 12%".into(), t.vat));
            total = base + t.vat;
        }
        if ent && total >= calc::STAMP_RECEIPT_THRESHOLD {
            out.push((bi("Bea meterai", "Stamp duty"), calc::STAMP_DUTY));
            total += calc::STAMP_DUTY;
        }
        (out, total)
    };
    // Baris prorata + periode untuk tagihan pertama bila perhitungan mulai pada `from`.
    let periods = |from: NaiveDate| -> (NaiveDate, Vec<(String, i64)>) {
        let (issue, prorata) = first_invoice(from);
        let mut rows = Vec::new();
        if let Some((days, of)) = prorata {
            let end = issue - Duration::days(1);
            rows.push((
                bi(&format!("Prorata {}–{}", from.day(), short(end, false)), &format!("Pro-rata {}–{}", from.day(), short(end, true))),
                mrc * days / of,
            ));
        }
        let last = issue + Months::new(months as u32 - 1);
        let label = if months == 1 {
            let (a, c) = month_bi(issue);
            bi(&a, &c)
        } else {
            let ((a, c), (x, y)) = (month_bi(issue), month_bi(last));
            bi(&format!("{a} – {x}"), &format!("{c} – {y}"))
        };
        rows.push((label, mrc * months));
        (issue, rows)
    };
    let next_box = || {
        let (r, t) = bill(vec![(bi(&format!("MRC {months} bulan"), &format!("{months}-month fee")), mrc * months)]);
        BillBox { title: bi("Tagihan Berikutnya", "Subsequent Invoices"), hint: bi("Terbit tanggal 1 di awal setiap periode", "Issued on the 1st of each period"), rows: r, total: t }
    };
    let issued = |d: NaiveDate| bi(&format!("Terbit {}", halves(&long_bi(d)).0), &format!("Issued {}", halves(&long_bi(d)).1));
    let day = |d: NaiveDate, id: &str, en: &str| bi(&format!("{} · {id}", short(d, false)), &format!("{} · {en}", short(d, true)));
    let stamp = if ent {
        (" Bea meterai Rp10.000 dikenakan apabila total tagihan (termasuk PPN) Rp10.000.000 atau lebih.", " Stamp duty of Rp10,000 applies when the invoice total including VAT is Rp10,000,000 or more.")
    } else {
        ("", "")
    };
    bar(&mut b, &mut n, "Penagihan", "Billing", None);
    if project {
        let staged = doc.field("otc_terms") == "STAGED";
        if staged {
            let parts = super::docs::split_amount(nrc, &[50, 30, 20]);
            let whens = [
                bi("Setelah formulir ditandatangani", "After the form is signed"),
                bi("Saat WO terbit", "When the work order is issued"),
                bi("Setelah SHC ditandatangani", "After the SHC is signed"),
            ];
            let mut total = 0;
            let boxes = parts
                .iter()
                .zip([50, 30, 20])
                .zip(whens)
                .enumerate()
                .map(|(i, ((v, pct), when))| {
                    let (r, t) = bill(vec![(bi("Nilai termin", "Instalment"), *v)]);
                    total += t;
                    BillBox { title: bi(&format!("Termin {} · {pct}%", i + 1), &format!("Instalment {} · {pct}%", i + 1)), hint: when, rows: r, total: t }
                })
                .collect();
            b.push(SofBlock::Boxes(boxes));
            b.push(SofBlock::Steps(vec![
                (bi("Formulir ditandatangani", "Form signed"), bi("Tagihan termin 1 terbit.", "Instalment 1 invoiced.")),
                (bi("MSA ditandatangani", "MSA signed"), bi("Termin 1 lunas, WO terbit, termin 2 ditagih.", "Instalment 1 paid, work order issued, instalment 2 invoiced.")),
                (bi("Pekerjaan selesai · SHC", "Work done · SHC"), bi("Hasil pekerjaan diserahterimakan.", "The work is handed over.")),
                (bi("Pelunasan", "Settlement"), bi("Tagihan termin 3 terbit.", "Instalment 3 invoiced.")),
            ]));
            b.push(SofBlock::Note(bi(
                &format!("Catatan: total seluruh tagihan {}{}. Angka di atas simulasi; jumlah pasti tercantum di faktur tagihan.", money(total), if ent { ", termasuk PPN dan bea meterai" } else { "" }),
                &format!("Note: all invoices total {}{}. The figures are a simulation; exact amounts are on the invoice.", money(total), if ent { ", including VAT and stamp duty" } else { "" }),
            ), true));
        } else {
            let (r, t) = bill(vec![(bi("Nilai proyek", "Project value"), nrc)]);
            b.push(SofBlock::Boxes(vec![BillBox { title: bi("Tagihan Proyek (Lunas)", "Project Invoice (Paid in Full)"), hint: bi("Terbit setelah formulir ditandatangani", "Issued after the form is signed"), rows: r, total: t }]));
            b.push(SofBlock::Note(bi(
                &format!("Catatan: pekerjaan dimulai setelah tagihan lunas dan MSA ditandatangani. Tagihan jatuh tempo {due} hari sejak terbit."),
                &format!("Note: work starts after the invoice is paid and the MSA is signed. The invoice is due {due} days after issue."),
            ), true));
        }
    } else if partnership {
        let mut boxes = Vec::new();
        if nrc > 0 {
            let staged = doc.field("otc_terms") == "STAGED";
            let (r, t) = bill(vec![(bi("NRC", "NRC"), nrc)]);
            boxes.push(BillBox {
                title: if staged { bi("Tagihan Instalasi (Termin)", "Installation Invoice (Instalments)") } else { bi("Tagihan Instalasi (Lunas)", "Installation Invoice (Paid in Full)") },
                hint: if staged { bi("50% setelah SOF · 30% setelah WO internal · 20% setelah SAC", "50% after SOF · 30% after the internal work order · 20% after SAC") } else { bi("Terbit setelah formulir ditandatangani", "Issued after the form is signed") },
                rows: r,
                total: t,
            });
        }
        // MRC Internet Partnership tanpa PPN.
        let (mut r, mut t) = (vec![(bi("MRC 1 bulan", "1 month fee"), mrc)], mrc);
        if ent && mrc >= calc::STAMP_RECEIPT_THRESHOLD {
            r.push((bi("Bea meterai", "Stamp duty"), calc::STAMP_DUTY));
            t += calc::STAMP_DUTY;
        }
        boxes.push(BillBox { title: bi("Tagihan Bulanan (Simulasi)", "Monthly Invoice (Simulation)"), hint: bi("Mulai setelah WO Internet Partnership ditandatangani", "Starts once the Internet Partnership work order is signed"), rows: r, total: t });
        b.push(SofBlock::Boxes(boxes));
        b.push(SofBlock::Note(bi(
            &format!("Catatan: tanpa masa uji coba. Penagihan bulanan dimulai sejak WO Internet Partnership ditandatangani. Setiap tagihan jatuh tempo {due} hari sejak terbit."),
            &format!("Note: there is no trial period. Monthly billing starts once the Internet Partnership work order is signed. Each invoice is due {due} days after issue."),
        ), true));
    } else if network {
        let shc = start + Duration::days(7);
        let (issue, rows) = periods(shc);
        let mut boxes = Vec::new();
        if nrc > 0 {
            let dp70 = doc.field("otc_terms") == "DP70";
            let (r, t) = bill(vec![(bi("NRC", "NRC"), nrc)]);
            boxes.push(BillBox {
                title: bi("Tagihan Instalasi", "Installation Invoice"),
                hint: if dp70 { bi("70% sebelum instalasi · 30% setelah SHC", "70% before installation · 30% after SHC") } else { bi("Terbit setelah formulir ini ditandatangani", "Issued after this form is signed") },
                rows: r,
                total: t,
            });
        }
        let (r, t) = bill(rows);
        boxes.push(BillBox { title: bi("Tagihan Bulanan Pertama (Simulasi)", "First Monthly Invoice (Simulation)"), hint: issued(issue), rows: r, total: t });
        b.push(SofBlock::Boxes(boxes));
        b.push(SofBlock::Steps(vec![
            (bi("Formulir ditandatangani", "Form signed"), bi("Tagihan instalasi terbit. Instalasi dimulai setelah pembayaran diterima.", "Installation invoiced; work starts after payment.")),
            (day(start, "SAC", "SAC"), bi("Instalasi selesai, dilanjutkan uji coba 7 hari tanpa biaya.", "Installation done, then a free 7-day trial.")),
            (day(shc, "SHC", "SHC"), bi("Uji coba selesai, perhitungan MRC dimulai.", "Trial complete, monthly charges start.")),
            (day(issue, "dan seterusnya", "and so on"), bi("Tagihan pertama berisi prorata dan periode berjalan. Berikutnya setiap tanggal 1.", "The first invoice covers the pro-rata and current period; then every 1st.")),
        ]));
        b.push(SofBlock::Note(bi(
            &format!("Catatan: uji coba hanya untuk sambungan baru dan tidak ditagihkan. Jika SHC ditandatangani tepat tanggal 1, tagihan pertama terbit hari itu tanpa prorata. Setiap tagihan jatuh tempo {due} hari sejak terbit.{} Angka di atas simulasi; jumlah pasti tercantum di faktur tagihan.", stamp.0),
            &format!("Note: the trial applies to new connections and is not billed. If the SHC is signed on the 1st, the first invoice is issued that day with no pro-rata. Each invoice is due {due} days after issue.{} The figures are a simulation; exact amounts are on the invoice.", stamp.1),
        ), true));
    } else {
        // Cloud (aktif saat SAC) dan Managed berlangganan (aktif saat WO mulai).
        let (issue, mut rows) = periods(start);
        // Cloud: biaya sekali bayar ditagih sendiri, di tanggal formulir ini ditandatangani.
        let upfront = cloud && nrc > 0;
        let mut boxes = Vec::new();
        if upfront {
            let (r, t) = bill(vec![(bi("NRC", "NRC"), nrc)]);
            boxes.push(BillBox { title: bi("Tagihan NRC", "One-time Invoice"), hint: bi("Terbit setelah formulir ini ditandatangani", "Issued after this form is signed"), rows: r, total: t });
        }
        let (r, t) = bill(std::mem::take(&mut rows));
        boxes.push(BillBox { title: bi("Tagihan Pertama (Simulasi)", "First Invoice (Simulation)"), hint: issued(issue), rows: r, total: t });
        boxes.push(next_box());
        b.push(SofBlock::Boxes(boxes));
        let second = issue + Months::new(months as u32);
        let steps = if upfront {
            vec![
                (bi("Formulir ditandatangani", "Form signed"), bi("Faktur tagihan NRC terbit. Instalasi dimulai setelah pembayaran diterima.", "The one-time invoice is issued; installation starts after payment.")),
                (day(start, "Layanan aktif", "Service active"), bi("SAC ditandatangani, perhitungan MRC dimulai.", "SAC signed, monthly charges start.")),
                (day(issue, "Tagihan pertama", "First invoice"), bi("Prorata dan periode berjalan.", "Pro-rata + current period.")),
                (day(second, "Dan seterusnya", "And so on"), bi("Berulang setiap periode selama masa kontrak.", "Repeats each period for the contract term.")),
            ]
        } else if cloud {
            vec![
                (day(start, "Layanan aktif", "Service active"), bi("SAC ditandatangani, perhitungan biaya dimulai.", "SAC signed, charges start.")),
                (day(issue, "Tagihan pertama", "First invoice"), bi("Prorata dan periode berjalan.", "Pro-rata + current period.")),
                (day(second, "Tagihan kedua", "Second invoice"), bi("Periode berikutnya.", "The next period.")),
                (bi("Dan seterusnya", "And so on"), bi("Berulang setiap periode selama masa kontrak.", "Repeats each period for the contract term.")),
            ]
        } else {
            vec![
                (bi("Formulir ditandatangani", "Form signed"), bi("Data dan akses perangkat diserahkan.", "Device data and access handed over.")),
                (day(start, "WO", "Work order"), bi("Pengelolaan dimulai sesuai WO.", "Management starts per the work order.")),
                (day(issue, "Tagihan pertama", "First invoice"), bi("Prorata dan periode berjalan.", "Pro-rata + current period.")),
                (day(second, "Dan seterusnya", "And so on"), bi("Periode berjalan saja.", "Current period only.")),
            ]
        };
        b.push(SofBlock::Steps(steps));
        let what = if cloud { ("layanan aktif", "the service starts") } else { ("pengelolaan dimulai", "management starts") };
        b.push(SofBlock::Note(bi(
            &format!("Catatan: jika {} tepat tanggal 1, tagihan pertama terbit hari itu tanpa prorata. Setiap tagihan jatuh tempo {due} hari sejak terbit.{} Angka di atas simulasi; jumlah pasti tercantum di faktur tagihan.", what.0, stamp.0),
            &format!("Note: if {} on the 1st, the first invoice is issued that day with no pro-rata. Each invoice is due {due} days after issue.{} The figures are a simulation; exact amounts are on the invoice.", what.1, stamp.1),
        ), true));
    }

    // ── Rincian layanan
    bar(&mut b, &mut n, "Rincian layanan", "Service details", None);
    let quote_no = doc.quotation_number.clone().unwrap_or_default();
    let term: i64 = doc.field("contract_months").parse().unwrap_or(12);
    let sla = sla_for(doc.service_line.as_deref(), transit, &doc.field("sla")).unwrap_or_default();
    // Layanan = nama kategori produk bulanan; layanan sekali bayar saja memakai nama layanannya.
    let mut service: Vec<String> = Vec::new();
    for (k, i) in items.iter().enumerate().filter(|(_, i)| i.line_kind == "MRC" || project) {
        let v = product(k).category.unwrap_or_else(|| i.description.clone());
        if !service.contains(&v) {
            service.push(v);
        }
    }
    if service.is_empty() {
        service = items.iter().map(|i| i.description.clone()).collect();
    }
    let location = products.iter().find_map(|p| p.location.clone().filter(|l| !l.trim().is_empty())).unwrap_or_else(|| if cloud { String::new() } else { doc.field("install_address") });
    let service_row = pair("Layanan", "Service", service.join(", "));
    let location_row = if bandwidth || transit {
        let point: Option<String> = sqlx::query_scalar("SELECT NULLIF(k.address, '') FROM billing_documents d JOIN coverage_checks k ON k.id = d.coverage_id WHERE d.id = $1")
            .bind(doc.quotation_id)
            .fetch_optional(&state.db)
            .await?
            .flatten();
        pair("Titik A (interkoneksi)", "Point A (interconnection)", dash(point.unwrap_or_default().trim_start_matches("Titik interkoneksi ")))
    } else if network {
        pair("Titik B (last mile)", "Point B (last mile)", dash(&location))
    } else {
        pair("Lokasi", "Location", dash(&location))
    };
    let plain_location = location_row.clone();
    let schedule = planned.map(long_bi).unwrap_or_else(|| "—".into());
    let install = match quote.install_days {
        Some(d) => bi(&format!("Maksimal {d} hari kerja"), &format!("At most {d} working days")),
        None => bi("1–30 hari kerja, paling lambat 60 hari kerja", "1–30 working days, at most 60 working days"),
    };
    // Cloud: hitungan hari kerja instalasi punya titik mulai, sama dengan S&K penawaran.
    let install = if cloud {
        let (mut id, mut en) = (halves(&install).0.to_string(), halves(&install).1.to_string());
        id.push_str(if ent { " sejak formulir dan MSA ditandatangani" } else { " sejak formulir ditandatangani" });
        en.push_str(if ent { " after this form and the MSA are signed" } else { " after this form is signed" });
        if nrc > 0 {
            id.push_str(" serta pembayaran NRC diterima");
            en.push_str(" and the one-time fee is received");
        }
        bi(&id, &en)
    } else if network {
        // Titik mulai hitungan sama dengan S&K penawaran.
        let (mut id, mut en) = (halves(&install).0.to_string(), halves(&install).1.to_string());
        match (transit, nrc > 0) {
            (true, true) => { id.push_str(" sejak formulir ditandatangani, NRC dibayar, dan data BGP lengkap"); en.push_str(" after this form is signed, the one-time fee is paid and BGP data is complete"); }
            (true, false) => { id.push_str(" sejak formulir ditandatangani dan data BGP lengkap"); en.push_str(" after this form is signed and BGP data is complete"); }
            (false, true) => { id.push_str(" sejak formulir ditandatangani dan NRC dibayar"); en.push_str(" after this form is signed and the one-time fee is paid"); }
            (false, false) => { id.push_str(" sejak formulir ditandatangani"); en.push_str(" after this form is signed"); }
        }
        bi(&id, &en)
    } else {
        install
    };
    let time_label = if cloud { ("Target Aktif", "Activation Target") } else { ("Waktu Instalasi", "Installation Time") };
    // Cloud: tanggal target dari inquiry pelanggan menggantikan hitungan hari kerja.
    let target = match doc.quotation_id {
        Some(q) if cloud => super::billing_pdf::inquiry_target(&state.db, q).await?,
        _ => None,
    };
    let install = match target {
        Some(v) => NaiveDate::parse_from_str(&v, "%Y-%m-%d").map(long_bi).unwrap_or(v),
        None => install,
    };
    let terms_row = pair("Syarat & Ketentuan", "Terms & Conditions", bi(&format!("Mengikuti S&K pada penawaran No. {quote_no}"), &format!("Per the Terms in quotation No. {quote_no}")));
    let sla_row = ("SLA".to_string(), bi(&format!("Ketersediaan {sla}% per bulan, di luar pemeliharaan terjadwal"), &format!("{}% availability per month, excluding scheduled maintenance", sla.replace(',', "."))));
    let since = |doc_id: &str, doc_en: &str| pair("Masa Kontrak", "Contract Term", bi(&format!("{term} bulan sejak {doc_id}, diperpanjang otomatis setiap {term} bulan"), &format!("{term} months from {doc_en}, renewed automatically every {term} months")));
    let (mut lhs, mut rhs) = if project {
        let m = quote.work_months.unwrap_or(3);
        (
            vec![
                service_row,
                location_row,
                pair("Waktu Pengerjaan", "Duration", bi(&format!("Maksimal {m} bulan"), &format!("At most {m} months"))),
                pair("Garansi", "Warranty", bi("30 hari sejak seluruh pekerjaan selesai dan diserahterimakan (SHC)", "30 days from completion and handover of all work (SHC)")),
            ],
            vec![pair("Jadwal Mulai", "Start Date", schedule), terms_row],
        )
    } else if subscription {
        (
            vec![service_row, location_row, pair("Mulai Pengelolaan", "Management Start", schedule), pair("Masa Kontrak", "Contract Term", bi("Bulanan, tanpa masa kontrak minimum", "Monthly, no minimum term"))],
            vec![pair("Jam Layanan NOC", "NOC Hours", bi("24 jam × 7 hari", "24 hours × 7 days")), pair("Akses", "Access", bi("Jarak jauh dan kunjungan ke lokasi", "Remote and on-site visits")), terms_row],
        )
    } else if cloud {
        let mut l = vec![service_row, location_row, pair(time_label.0, time_label.1, install), pair("Jadwal Instalasi", "Installation Date", schedule)];
        let mut r = vec![since("SAC", "SAC"), sla_row, terms_row];
        if colo {
            l.push(pair("Penempatan Rak", "Rack Placement", bi("Ditentukan saat instalasi dan dicantumkan di SAC", "Set at installation and recorded in the SAC")));
            r.insert(0, pair("Akses Data Center", "Data Center Access", bi("Hanya orang yang terdaftar di sistem", "Only people registered in the system")));
        }
        (l, r)
    } else if partnership {
        (
            vec![service_row, location_row, pair(time_label.0, time_label.1, install), pair("Jadwal Instalasi", "Installation Date", schedule)],
            vec![
                pair("Masa Kerja Sama", "Partnership Term", bi(&format!("{term} bulan sejak WO Internet Partnership, diperpanjang berdasarkan evaluasi"), &format!("{term} months from the partnership work order, renewed after evaluation"))),
                sla_row,
                terms_row,
            ],
        )
    } else if transit {
        (vec![service_row, location_row, pair("Waktu Instalasi", "Installation Time", install), pair("Jadwal Instalasi", "Installation Date", schedule)], vec![since("SHC", "SHC"), sla_row, terms_row])
    } else {
        (vec![service_row, location_row, pair(time_label.0, time_label.1, install), pair("Jadwal Instalasi", "Installation Date", schedule)], vec![since("SHC", "SHC"), sla_row, terms_row])
    };
    // Network: titik A sisi kami dicatat di SAC (kecuali backhaul, diminta pelanggan); titik B sisi pelanggan.
    if network && !partnership {
        let (address, coords, pop, point_b): (String, String, String, String) = sqlx::query_as("SELECT k.address, k.coords, k.pop, k.point_b FROM billing_documents d JOIN coverage_checks k ON k.id = d.coverage_id WHERE d.id = $1")
            .bind(doc.quotation_id)
            .fetch_optional(&state.db)
            .await?
            .unwrap_or_default();
        let later = bi("Dicantumkan di SAC", "Recorded in the SAC");
        let or = |v: &str, d: &str| if v.trim().is_empty() { d.to_string() } else { v.to_string() };
        let rows = if bandwidth || transit {
            let filled = doc.field("point_b");
            vec![
                pair("Lokasi Layanan", "Service Location", or(address.trim_start_matches("Titik interkoneksi "), &later)),
                pair("Titik A", "Point A", later.clone()),
                pair("Titik B", "Point B", or(if filled.is_empty() { &point_b } else { &filled }, "—")),
            ]
        } else {
            let a = if super::billing_pdf::is_backhaul(&state.db, &mrc_names).await? { or(&pop, "—") } else { later.clone() };
            let end = [address.as_str(), coords.as_str()].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" \u{b7} ");
            vec![pair("Titik A", "Point A", a), pair("Titik B", "Point B", or(&end, &or(&location, "—")))]
        };
        if let Some(i) = lhs.iter().position(|r| *r == plain_location) {
            lhs.splice(i..=i, rows);
        }
    }
    b.push(SofBlock::Cols(std::mem::take(&mut lhs), std::mem::take(&mut rhs)));
    if cloud && !doc.field("device_list").is_empty() {
        b.push(SofBlock::Wide(vec![pair("Daftar Perangkat", "Device List", doc.field("device_list"))]));
    }

    // ── Informasi teknis & titik terminasi (diisi pelanggan); isian "Dari Kami" ada di SAC.
    let f = |k: &str| dash(doc.field(k));
    if network {
        bar(&mut b, &mut n, "Informasi teknis", "Technical information", Some(bi("(diisi pelanggan)", "(filled in by the customer)")));
        if transit {
            b.push(SofBlock::Cols(vec![pair("Mode Routing", "Routing Mode", "BGP"), ("MTU".into(), f("tech_mtu"))], vec![("IPv6".into(), f("tech_ipv6")), ("Jumbo Frame".into(), f("tech_jumbo"))]));
            b.push(SofBlock::Sub(bi("Data BGP", "BGP Data"), None));
            b.push(SofBlock::Cols(
                vec![("ASN".into(), f("bgp_asn")), ("AS-SET".into(), f("bgp_asset")), ("Prefix Address".into(), dash(doc.field("bgp_prefix")))],
                vec![("ASN Downstream".into(), f("bgp_down_asn")), ("Prefix Downstream".into(), f("bgp_down_prefix"))],
            ));
            b.push(SofBlock::Note(bi("ASN, AS-SET, dan seluruh prefiks (termasuk downstream) wajib terdaftar atas nama pemiliknya di RIR/NIR (APNIC, IDNIC, atau RIPE NCC), memiliki objek route dan RPKI yang valid, serta mengikuti batas Maximum Prefix dan AS Path Length pada S&K. Penambahan prefiks diajukan terlebih dahulu untuk didaftarkan pada filter.", "The ASN, AS-SET and all prefixes (including downstream) must be registered in the owner's name with an RIR/NIR (APNIC, IDNIC or RIPE NCC), have valid route objects and RPKI, and follow the Maximum Prefix and AS Path Length limits in the Terms. New prefixes are submitted in advance to be added to the filters."), false));
        } else {
            b.push(SofBlock::Cols(vec![pair("Mode IP", "IP Mode", f("tech_ip_mode")), ("Jumbo Frame".into(), f("tech_jumbo"))], vec![("MTU".into(), f("tech_mtu")), ("IPv6".into(), f("tech_ipv6"))]));
            if !doc.field("tech_rdns").trim().is_empty() {
                b.push(SofBlock::Wide(vec![("Reverse DNS (PTR)".into(), doc.field("tech_rdns"))]));
            }
            if !bandwidth {
            bar(&mut b, &mut n, "Titik terminasi", "Termination points", Some(bi("(diisi pelanggan)", "(filled in by the customer)")));
            b.push(SofBlock::Sub2(bi("Lokasi pelanggan", "Customer site"), bi("Akses lokasi", "Site access")));
            b.push(SofBlock::Cols(
                vec![pair("Nama Lokasi", "Site Name", f("site_name")), pair("Koordinat", "Coordinates", f("site_coords")), pair("Gedung / Lantai / Ruang", "Building / Floor / Room", f("site_building")), pair("Tempat Perangkat", "Device Location", f("site_device"))],
                vec![pair("Pengelola Gedung", "Building Management", f("site_bm")), pair("Jam Akses", "Access Hours", f("site_hours")), pair("Persyaratan Gedung", "Building Requirements", f("site_rules"))],
            ));
            }
        }
    }

    // ── Setoran Internet Partnership
    if partnership {
        let pct = |key: &str, fallback: &str| {
            let own = doc.field(key);
            let v = if own.trim().is_empty() { fallback.to_string() } else { own };
            if v.trim().is_empty() { bi("Belum diisi", "Not set yet") } else { format!("{}%", v.trim()) }
        };
        bar(&mut b, &mut n, "Setoran Internet Partnership", "Internet Partnership remittance", Some(bi("disetor paling lambat setiap akhir bulan", "remitted by the end of each month")));
        b.push(SofBlock::Cols(vec![("BHP".into(), pct("bhp_pct", &company.partner_bhp_pct))], vec![("USO".into(), pct("uso_pct", &company.partner_uso_pct))]));
    }

    // ── Pembayaran
    bar(&mut b, &mut n, "Pembayaran", "Payment", None);
    let pay = company.payment_lines(ent);
    let finance = company.finance_email().to_string();
    let late = if project {
        bi("Pekerjaan dihentikan apabila tagihan termin belum dibayar", "Work stops while an instalment invoice is unpaid")
    } else if subscription {
        bi("Layanan dihentikan apabila tagihan belum dibayar 1 bulan", "Service stops when an invoice is unpaid for 1 month")
    } else if cloud {
        bi("Apabila tagihan belum dibayar selama 3 bulan berturut-turut, layanan ditangguhkan dan tagihan baru tidak diterbitkan sampai tunggakan dilunasi", "Service is suspended when invoices are unpaid 3 months in a row; no new invoices are issued until the arrears are paid")
    } else if network {
        bi("Apabila tagihan belum dibayar selama 1 bulan, layanan ditangguhkan dan tagihan baru tidak diterbitkan sampai tunggakan dilunasi", "Service is suspended when an invoice is unpaid for 1 month; no new invoices are issued until the arrears are paid")
    } else {
        bi("Layanan ditangguhkan apabila tagihan belum dibayar 1 bulan", "Service is suspended when an invoice is unpaid for 1 month")
    };
    b.push(SofBlock::Cols(
        vec![
            pair("Cara Bayar", "Method", if ent {
                bi("Transfer ke rekening resmi di bawah ini. Pembayaran ke rekening lain di luar tanggung jawab kami. Biaya transfer ditanggung pelanggan.", "Transfer to the official account below. We are not responsible for payments to other accounts. Transfer fees are borne by the customer.")
            } else {
                bi("Transfer ke rekening di bawah ini. Pembayaran ke rekening lain di luar tanggung jawab kami. Biaya transfer ditanggung pelanggan.", "Transfer to the account below. We are not responsible for payments to other accounts. Transfer fees are borne by the customer.")
            }),
            if ent { pair("Rekening Resmi", "Official Account", "") } else { pair("Rekening", "Account", "") },
            pair("Berita Transfer", "Transfer Remarks", if ent { bi("Nomor faktur tagihan dan nama perusahaan", "Invoice number and company name") } else { bi("Nomor faktur tagihan dan nama pelanggan", "Invoice number and customer name") }),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (k, v))| if i == 1 { (k, if pay.is_empty() { "[BANK] [NOMOR REKENING]".into() } else { pay.join("\n") }) } else { (k, v) })
        .collect(),
        vec![
            pair("Konfirmasi", "Confirmation", bi(&format!("Unggah bukti transfer di sistem atau kirimkan ke {finance}"), &format!("Upload proof of transfer in the system or send it to {finance}"))),
            pair("Dokumen", "Documents", if ent { bi("Faktur tagihan dikirim ke kontak Keuangan. Kuitansi dan faktur pajak terbit setelah lunas.", "Invoices go to the Finance contact. Receipt and tax invoice follow payment.") } else { bi("Faktur tagihan dikirim melalui email. Kuitansi terbit setelah lunas.", "Invoices are sent by email. The receipt follows payment.") }),
            pair("Keterlambatan", "Late Payment", late),
        ],
    ));

    // ── Ketentuan layanan (Managed)
    let terms_no = n + 1;
    let who = if ent { ("perusahaan pelanggan", "customer company") } else { ("pelanggan", "customer") };
    if subscription {
        bar(&mut b, &mut n, "Ketentuan layanan", "Service terms", None);
        b.push(SofBlock::Numbered(vec![
            bi(&format!("Biaya jasa pengelolaan dihitung per level layanan sesuai jumlah dan kompleksitas perangkat. Penambahan perangkat dalam batas kuota tidak mengubah MRC; apabila melebihi kuota, level dinaikkan sesuai penawaran baru. Penurunan level tidak dapat dilakukan selama lingkup pekerjaan dan {} masih sama.", who.0), &format!("The management fee is set per service level by the number and complexity of devices. Adding devices within the quota does not change the monthly fee; beyond it the level is raised under a new quotation. The level cannot be lowered while the scope and {} stay the same.", who.1)),
            bi(&format!("Perangkat yang dikelola wajib milik {} yang tercantum di formulir ini; perangkat milik pihak lain tidak dapat dimasukkan dan wajib dipesan sendiri oleh pemiliknya.", who.0), &format!("Managed devices must be owned by the {} named in this form; devices owned by others cannot be included and must be ordered by their owner.", who.1)),
            bi("Perangkat yang melebihi kuota tidak dikelola sampai penawaran baru disetujui.", "Devices above the quota are not managed until a new quotation is approved."),
            bi("Cadangan data dan konfigurasi menjadi tanggung jawab pelanggan. Apabila pelanggan tidak memberikan akses yang diperlukan, tagihan tetap berjalan.", "Data and configuration backups are the customer's responsibility. If the customer withholds required access, billing continues."),
            bi("Pekerjaan di luar lingkup pengelolaan, termasuk penggantian suku cadang di luar garansi, ditagihkan terpisah setelah disetujui pelanggan.", "Work outside the scope, including out-of-warranty spare parts, is billed separately after the customer approves it."),
            bi("Layanan berjalan bulanan tanpa masa kontrak minimum. Permohonan berhenti diajukan paling lambat 30 hari sebelum tanggal berhenti; tagihan berjalan hingga tanggal tersebut.", "The service runs monthly with no minimum term. A request to stop is submitted at least 30 days before the stop date; billing continues until then."),
            bi("Kunjungan dilakukan ke lokasi yang terjangkau dari domisili teknisi kami dan mengikuti jadwal teknisi kami; akses dan fasilitas di lokasi disediakan pelanggan.", "Visits cover sites reachable from our technician's base and follow our technician's schedule; the customer provides access and facilities."),
            bi("Apabila tagihan belum dibayar selama 1 (satu) bulan, seluruh pekerjaan dan penanganan dihentikan. Dokumentasi, konfigurasi, dan layanan akses dari kami ditahan, sedangkan kata sandi utama perangkat tetap dapat digunakan pelanggan. Tagihan baru tidak diterbitkan sampai tunggakan dilunasi.", "If an invoice is unpaid for one (1) month, all work stops; our documentation, configuration and access services are withheld (the customer keeps the devices' main passwords); no new invoices are issued until the arrears are paid."),
        ]));
    }
    if project {
        bar(&mut b, &mut n, "Ketentuan layanan", "Service terms", None);
        let termin = if doc.field("otc_terms") == "STAGED" {
            bi("Termin 1 (50%) terbit setelah formulir ini ditandatangani, jatuh tempo 7 (tujuh) hari sejak terbit.\nTermin 2 (30%) terbit saat WO terbit, jatuh tempo 7 (tujuh) hari sejak terbit; apabila belum dibayar, pekerjaan dihentikan sampai dibayar.\nTermin 3 (20%) terbit setelah SHC ditandatangani, jatuh tempo 14 (empat belas) hari sejak terbit; selama belum dibayar, garansi 30 (tiga puluh) hari belum berlaku.", "Instalment 1 (50%) is invoiced after this form is signed, due 7 days after issue.\nInstalment 2 (30%) is invoiced with the work order, due 7 days after issue; work stops while it is unpaid.\nInstalment 3 (20%) is invoiced after the SHC, due 14 days after issue; the 30-day warranty does not apply while it is unpaid.")
        } else {
            bi(&format!("Nilai proyek ditagihkan sekali setelah formulir ini ditandatangani, jatuh tempo {due} hari sejak terbit."), &format!("The project value is invoiced once after this form is signed, due {due} days after issue."))
        };
        b.push(SofBlock::Numbered(vec![
            bi("Apabila pelanggan membatalkan pekerjaan, termin yang sudah dibayar tidak dapat dikembalikan. Pekerjaan dan barang yang sudah dikeluarkan dan nilainya melebihi termin yang dibayar tetap ditagihkan.", "If the customer cancels, instalments already paid are not refunded. Work and goods already delivered that exceed the amount paid are still billed."),
            termin,
            bi("Barang tetap menjadi milik kami sampai seluruh tagihan lunas.", "Goods remain our property until all invoices are paid."),
            bi("Apabila lokasi belum siap atau akses tertunda, jadwal pekerjaan mundur sesuai lamanya penundaan, dan pekerjaan tambahan yang timbul ditagihkan.", "If the site is not ready or access is delayed, the schedule moves by the length of the delay and any extra work is billed."),
        ]));
    }

    // ── Pernyataan Pelanggan
    let with_terms = subscription || project;
    let mut s: Vec<String> = vec![
        bi(
            &format!("Data dalam formulir ini diisi otomatis oleh sistem berdasarkan data yang dimasukkan pelanggan saat pendaftaran. Pelanggan menyatakan seluruh data dan dokumen yang diberikan benar dan sah, serta telah membaca, memahami, dan menyetujui S&K pada penawaran rujukan formulir ini{}.", if with_terms { format!(" serta Ketentuan Layanan pada poin {terms_no}") } else { String::new() }),
            &format!("The data in this form is generated by the system from data knowingly entered by the customer at registration. The customer declares that all data and documents are true and valid, and has read, understood and agreed to the Terms in the quotation this form refers to{}.", if with_terms { format!(" and the Service Terms in section {terms_no}") } else { String::new() }),
        ),
        if ent { bi("Formulir ditandatangani oleh penanggung jawab yang berwenang mewakili perusahaan atau penerima kuasanya.", "This form is signed by a person authorised to represent the company, or their attorney-in-fact.") } else { bi("Formulir ditandatangani oleh pelanggan sendiri atau penerima kuasanya.", "This form is signed by the customer, or their attorney-in-fact.") },
        bi("Formulir berlaku selama penawaran rujukannya berlaku. Apabila belum ditandatangani hingga tanggal tersebut, formulir batal dan diterbitkan ulang.", "This form is valid as long as its quotation. If unsigned by then, it is void and reissued."),
    ];
    let changes = if ent {
        bi("Perubahan data perusahaan dan kontak wajib diperbarui melalui sistem.", "Changes to company and contact data must be updated through the system.")
    } else {
        bi("Perubahan data dan kontak wajib diperbarui melalui sistem.", "Changes to personal and contact data must be updated through the system.")
    };
    let both = |a: &str, x: &str, extra: &str| bi(&format!("{a} {}", halves(extra).0), &format!("{x} {}", halves(extra).1));
    let sla_credit = bi(
        "Apabila total gangguan dalam satu bulan melewati batas SLA, faktur tagihan berikutnya dipotong sebesar MRC ÷ jumlah hari pada bulan tersebut × jam gangguan di atas batas SLA ÷ 24; tidak termasuk pemeliharaan terjadwal, gangguan akibat perangkat pelanggan, gangguan pihak ketiga, dan keadaan di luar kendali kami. Tidak ada ganti rugi lain atas gangguan layanan di luar potongan ini.",
        "If total downtime in a month exceeds the SLA limit, the next invoice is reduced by the monthly fee ÷ days in that month × downtime hours above the limit ÷ 24; scheduled maintenance, faults from customer equipment, third-party faults and events beyond our control are excluded. There is no other compensation for service disruption.",
    );
    let price = bi("Harga dapat disesuaikan saat perpanjangan kontrak dengan pemberitahuan tertulis paling lambat 60 (enam puluh) hari sebelum masa kontrak berakhir.", "Prices may be adjusted at renewal with written notice at least 60 (sixty) days before the contract ends.");
    let cap = bi("Kami tidak menanggung kehilangan data, kerugian usaha, atau kerugian tidak langsung lainnya. Kelalaian teknisi kami harus dibuktikan secara tertulis; apabila terbukti, tanggung jawab kami paling banyak sebesar biaya 1 (satu) bulan layanan.", "We are not liable for data loss, business loss or other indirect loss. Negligence of our technicians must be proven in writing; if proven, our liability is at most one (1) month of service fees.");
    let force = bi("Kami tidak bertanggung jawab atas kegagalan akibat keadaan di luar kendali wajar, seperti bencana alam, kebakaran, huru-hara, kebijakan pemerintah, pemadaman listrik, atau gangguan jaringan pihak ketiga berskala luas.", "We are not liable for failures caused by events beyond reasonable control, such as natural disasters, fire, riots, government policy, power outages or wide third-party network disruption.");
    let early = ("Pemutusan sebelum masa kontrak berakhir dikenakan biaya sebesar seluruh sisa masa kontrak (MRC × sisa bulan), kecuali karena masalah teknis dari pihak kami.", "Ending before the contract term expires costs the whole remaining term (monthly fee × remaining months), except for our technical fault.");
    if subscription {
        s.push(bi("Pengelolaan dimulai berdasarkan WO setelah data dan akses perangkat diterima. Tagihan pertama terbit tanggal 1 bulan berikutnya, berisi prorata sejak tanggal mulai dan periode berjalan; tagihan selanjutnya terbit tanggal 1 di awal setiap periode. Formulir ini, penawaran, dan WO menjadi dasar layanan dan penagihan.", "Management starts under a work order once device data and access are received. The first invoice is issued on the 1st of the following month with the pro-rata and current period; later invoices on the 1st of each period. This form, the quotation and the work order are the basis of the service and billing."));
        s.push(bi("Kami tidak menanggung kehilangan data, kerugian usaha, atau kerugian tidak langsung lainnya. Kerusakan akibat usia perangkat, gangguan listrik, serangan siber, atau perubahan konfigurasi oleh pihak lain berada di luar tanggung jawab kami. Kami juga tidak bertanggung jawab atas kegagalan akibat keadaan di luar kendali wajar, seperti bencana alam, kebakaran, huru-hara, kebijakan pemerintah, pemadaman listrik, atau gangguan jaringan pihak ketiga berskala luas. Kelalaian teknisi kami harus dibuktikan secara tertulis; apabila terbukti, tanggung jawab kami paling banyak sebesar biaya 1 (satu) bulan layanan.", "We are not liable for data loss, business loss or other indirect loss. Damage from device age, power faults, cyber attacks or configuration changes by others is outside our liability, as are events beyond reasonable control such as natural disasters, fire, riots, government policy, power outages or wide third-party network disruption. Negligence of our technicians must be proven in writing; if proven, our liability is at most one (1) month of service fees."));
        s.push(both(&format!("Penambahan perangkat dan perubahan level layanan mengikuti Ketentuan Layanan pada poin {terms_no}, diajukan melalui sistem atau tim penjualan, dan dicatat sebagai revisi formulir ini."), &format!("Added devices and level changes follow the Service Terms in section {terms_no}, are requested through the system or sales, and are recorded as a revision of this form."), &changes));
    } else if project {
        s.push(bi("Pekerjaan proyek dikerjakan berdasarkan formulir ini, MSA, dan WO. Pekerjaan dimulai setelah tagihan termin 1 lunas dan MSA ditandatangani. Selesainya pekerjaan dicatat dalam SHC. SHC dianggap disetujui apabila tidak ada keberatan tertulis dalam 7 (tujuh) hari sejak disampaikan.", "The project is carried out under this form, the MSA and the work order. Work starts after instalment 1 is paid and the MSA is signed. Completion is recorded in the SHC, deemed approved if no written objection is made within 7 days."));
        s.push(bi("Kami tidak menanggung kehilangan data, kerugian usaha, atau kerugian tidak langsung lainnya. Kerusakan akibat usia perangkat, gangguan listrik, serangan siber, atau perubahan konfigurasi oleh pihak lain berada di luar tanggung jawab kami. Kelalaian teknisi kami harus dibuktikan secara tertulis; apabila terbukti, tanggung jawab kami paling banyak sebesar nilai jasa pekerjaan.", "We are not liable for data loss, business loss or other indirect loss. Damage from device age, power faults, cyber attacks or configuration changes by others is outside our liability. Negligence of our technicians must be proven in writing; if proven, our liability is at most the value of the work."));
        s.push(both("Perubahan lingkup pekerjaan diajukan melalui sistem atau tim penjualan, disetujui para pihak, dan dicatat sebagai revisi formulir ini.", "Scope changes are requested through the system or sales, agreed by both parties and recorded as a revision of this form.", &changes));
    } else if cloud {
        let msa = if ent { (" MSA ditandatangani bersama formulir ini sebelum layanan diaktifkan.", " The MSA is signed together with this form, before the service is activated.") } else { ("", "") };
        let early = ("Pemutusan sebelum masa kontrak berakhir dikenakan biaya sebesar seluruh sisa masa kontrak (MRC × sisa bulan), kecuali SLA tidak tercapai 3 bulan berturut-turut. Permohonan berhenti diajukan paling lambat 30 hari sebelum masa kontrak berakhir.", "Ending before the contract term expires costs the whole remaining term (monthly fee × remaining months), unless the SLA is missed 3 months in a row. A request to stop is submitted at least 30 days before the term ends.");
        s.push(bi(
            &format!("Kami menyiapkan dan mengaktifkan layanan sesuai rincian formulir ini. {}Aktivasi dicatat dalam SAC; masa kontrak dan penagihan MRC dimulai sejak SAC. SAC dianggap disetujui apabila tidak dikembalikan dalam 7 (tujuh) hari. {}{}", if nrc > 0 { "Faktur tagihan NRC terbit setelah formulir ini ditandatangani, dan instalasi dimulai setelah pembayaran diterima. " } else { "" }, early.0, msa.0),
            &format!("We prepare and activate the service as detailed here. {}Activation is recorded in the SAC; the term and monthly billing start from it. The SAC is deemed approved if not returned within 7 days. {}{}", if nrc > 0 { "The one-time invoice is issued after this form is signed, and installation starts after payment. " } else { "" }, early.1, msa.1),
        ));
        if colo {
            let keep = ("Perangkat pelanggan yang ditempatkan di data center menjadi tanggung jawab pelanggan. Apabila pelanggan menunggak atau berhenti berlangganan, kami berhak menahan perangkat tersebut di data center sampai seluruh tagihan lunas.", "Customer equipment placed in the data center is the customer's responsibility. If the customer is in arrears or stops subscribing, we may hold the equipment in the data center until all invoices are paid.");
            s.push(if ent {
                bi(&format!("{} Perangkat yang tidak ditebus dalam 6 (enam) bulan sejak pemberitahuan tertulis dapat kami jual atau lelang dengan kuasa pelanggan yang diberikan melalui formulir ini, sesuai ketentuan pada MSA.", keep.0), &format!("{} Equipment not redeemed within 6 (six) months of written notice may be sold or auctioned by us under the authority the customer grants through this form, as set out in the MSA.", keep.1))
            } else {
                bi(&format!("{} Perangkat yang tidak ditebus dalam 6 (enam) bulan sejak pemberitahuan tertulis dapat kami jual atau lelang; melalui formulir ini pelanggan memberi kami kuasa untuk itu. Hasilnya dipakai untuk melunasi tunggakan dan biaya penjualan, sisanya dikembalikan kepada pelanggan. Kami hanya mengurus fisik perangkat; seluruh data di dalamnya dihapus tanpa kami akses maupun simpan.", keep.0), &format!("{} Equipment not redeemed within 6 (six) months of written notice may be sold or auctioned by us; the customer grants us that authority through this form. Proceeds settle the arrears and sale costs, and the remainder is returned to the customer. We handle the hardware only; all data on it is erased without being accessed or kept.", keep.1))
            });
        }
        s.push(sla_credit);
        s.push(both("Perubahan layanan mengikuti S&K, diajukan melalui sistem atau tim penjualan, dan dicatat sebagai revisi formulir ini.", "Service changes follow the Terms, are requested through the system or sales, and are recorded as a revision of this form.", &changes));
        s.push(price);
        s.push(cap);
        if !ent {
            s.push(bi("Kami berhak memblokir layanan seketika tanpa pemberitahuan apabila perangkat pelanggan dipakai untuk spam, serangan DDoS, atau kegiatan yang melanggar hukum.", "We may block the service immediately without notice if the customer's equipment is used for spam, DDoS attacks or unlawful activity."));
            s.push(force);
        }
    } else if partnership {
        s.push(bi("Aktivasi dicatat dalam SAC. Setelah itu para pihak menandatangani WO Internet Partnership; penagihan dimulai sejak WO tersebut ditandatangani.", "Activation is recorded in the SAC. The parties then sign the Internet Partnership work order; billing starts once it is signed."));
        s.push(bi(early.0, early.1));
        s.push(changes);
        s.push(price);
        s.push(cap);
    } else {
        s.push(bi(
            "Kami menyiapkan dan mengaktifkan layanan sesuai rincian formulir ini. Selesainya instalasi dicatat dalam SAC, dilanjutkan uji coba 7 hari. Selama gangguan belum teratasi, uji coba diperpanjang 3 hari secara berulang. Setelah uji coba selesai dan layanan sesuai, para pihak menandatangani SHC; masa kontrak dan penagihan dimulai sejak SHC. SAC dianggap disetujui apabila tidak dikembalikan dalam 7 (tujuh) hari. Apabila tidak ada keluhan tertulis selama masa uji coba, SHC dianggap disetujui dan penagihan dimulai. Setelah SHC ditandatangani, para pihak menandatangani MSA. Selama MSA belum ditandatangani, formulir ini, penawaran, SAC, dan SHC menjadi dasar layanan dan penagihan.",
            "We prepare and activate the service as detailed here. Completion of installation is recorded in the SAC, followed by a 7-day trial. While an issue remains unsolved, the trial is extended by 3 days, repeatedly until it is solved. When the trial ends and the service is as specified, the parties sign the SHC; the term and billing start from it. The SAC is deemed approved if not returned within 7 days. With no written complaint during the trial, the SHC is deemed approved and billing starts. After the SHC, the parties sign the MSA. Until then this form, the quotation, the SAC and the SHC are the basis of service and billing.",
        ));
        let early = ("Pemutusan sebelum masa kontrak berakhir dikenakan biaya sebesar seluruh sisa masa kontrak (MRC × sisa bulan), kecuali SLA tidak tercapai 3 bulan berturut-turut.", "Ending before the contract term expires costs the whole remaining term (monthly fee × remaining months), unless the SLA is missed 3 months in a row.");
        s.push(bi(&format!("Biaya instalasi yang sudah dibayar tidak dapat dikembalikan. Setelah formulir ini ditandatangani, pelanggan wajib melanjutkan proses hingga layanan diterima dengan baik dan SHC ditandatangani; selama uji coba, kami menyelesaikan setiap kendala hingga layanan berjalan sesuai rincian formulir ini. {} Permohonan berhenti diajukan paling lambat 30 hari sebelum masa kontrak berakhir.", early.0), &format!("Installation fees already paid are not refunded. After signing this form the customer sees the process through until the service is accepted and the SHC is signed; during the trial we resolve every issue until the service works as detailed here. {} A request to stop is submitted at least 30 days before the term ends.", early.1)));
        s.push(bi("Perangkat milik pelanggan menjadi tanggung jawab pelanggan. Gangguan akibat tindakan pemerintah, termasuk undang-undang, peraturan, atau perintah otoritas yang berlaku, berada di luar SLA.", "Customer equipment is the customer's responsibility. Disruption caused by government action, including laws, regulations or orders of a competent authority, is outside the SLA."));
        s.push(sla_credit);
        s.push(both("Perubahan layanan (naik atau turun kapasitas maupun pindah lokasi) mengikuti S&K, diajukan melalui sistem atau tim penjualan, dan dicatat sebagai revisi formulir ini.", "Service changes (capacity up or down, or relocation) follow the Terms, are requested through the system or sales, and are recorded as a revision of this form.", &changes));
        s.push(price);
        s.push(cap);
    }
    b.push(SofBlock::Sub(bi("Pernyataan Pelanggan", "Customer Declaration"), None));
    b.push(SofBlock::Numbered(s));
    b.push(SofBlock::Signatures);
    Ok(Sof { summary, blocks: b })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_invoice_is_on_the_first() {
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert_eq!(first_invoice(d("2027-01-12")), (d("2027-02-01"), Some((20, 31))));
        assert_eq!(first_invoice(d("2027-02-01")), (d("2027-02-01"), None));
    }
}
