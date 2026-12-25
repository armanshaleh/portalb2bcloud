//! `wise-zone seed-demo` — fills the portal with a realistic demo set (customers, quotations, subscription
//! forms, work orders, activation & handover reports, MSA, invoices, services, tickets, prospects, vendors, POs).
//! Every demo record is recognisable: emails end in `@demo.example.com`, company names start with "DEMO",
//! product codes with `DMO-`, vendor names with "DEMO". `seed-demo --remove` deletes all of it again.
//! No email is sent: notifications created while seeding are marked as already emailed.

use crate::calc::{self, Line};
use crate::state::AppState;
use anyhow::{bail, Result};
use chrono::{Datelike, Duration, NaiveDate, TimeZone, Utc};
use rust_decimal::Decimal;
use serde_json::json;
use uuid::Uuid;

const DOMAIN: &str = "@demo.example.com";

/// Small deterministic generator so every run gives the same, varied data.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[(self.next() % v.len() as u64) as usize]
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
}

fn first_of_month(d: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).expect("date")
}

fn add_months(d: NaiveDate, n: i32) -> NaiveDate {
    let m0 = d.year() * 12 + d.month0() as i32 + n;
    NaiveDate::from_ymd_opt(m0.div_euclid(12), m0.rem_euclid(12) as u32 + 1, 1).expect("date")
}

fn at(d: NaiveDate, hour: u32) -> chrono::DateTime<Utc> {
    Utc.from_utc_datetime(&d.and_hms_opt(hour.saturating_sub(7), 0, 0).expect("time"))
}

/// A product of the demo catalogue: (code, name, line, kind, price, description).
const PRODUCTS: &[(&str, &str, &str, &str, i64, &str)] = &[
    ("DMO-IDD100", "Internet Dedicated 100 Mbps", "NETWORK", "MRC", 3_500_000, "Jalur akses serat optik, rasio 1:1, IP publik /31."),
    ("DMO-IDD200", "Internet Dedicated 200 Mbps", "NETWORK", "MRC", 6_200_000, "Jalur akses serat optik, rasio 1:1, IP publik /30."),
    ("DMO-IDD500", "Internet Dedicated 500 Mbps", "NETWORK", "MRC", 13_500_000, "Jalur akses serat optik, rasio 1:1, IP publik /29."),
    ("DMO-IPT1G", "IP Transit 1 Gbps", "NETWORK", "MRC", 9_000_000, "Sesi BGP IPv4 & IPv6, port SFP/SFP+, rasio 1:1."),
    ("DMO-L2-100", "Metro Ethernet 100 Mbps", "NETWORK", "MRC", 4_200_000, "Layanan L2 point-to-point antarlokasi."),
    ("DMO-INS", "Instalasi serat optik + perangkat", "NETWORK", "OTC", 2_500_000, "Penarikan kabel serat optik ke lokasi pelanggan dan pemasangan perangkat."),
    ("DMO-PTN200", "Internet Partnership 200 Mbps", "NETWORK", "MRC", 6_200_000, "Kemitraan agen: media transmisi sampai lokasi mitra."),
    ("DMO-INSPTN", "Instalasi Internet Partnership", "NETWORK", "OTC", 2_500_000, "Penarikan serat optik dan pemasangan perangkat di lokasi mitra."),
    ("DMO-XC", "Interkoneksi port", "NETWORK", "OTC", 1_500_000, "Penyambungan port di titik interkoneksi."),
    ("DMO-VPS4", "VPS 4 vCPU / 8 GB", "CLOUD", "MRC", 1_200_000, "SSD 160 GB, 1 IP publik."),
    ("DMO-VPS8", "VPS 8 vCPU / 16 GB", "CLOUD", "MRC", 2_300_000, "SSD 320 GB, 1 IP publik."),
    ("DMO-CLC1U", "Colocation 1U", "CLOUD", "MRC", 900_000, "Daya 1A, port 1 Gbps, 1 IP publik."),
    ("DMO-RACK", "Colocation Full Rack 42U", "CLOUD", "MRC", 18_000_000, "Daya 16A, 2 port 1 Gbps, akses 24/7."),
    ("DMO-INSRAK", "Instalasi perangkat ke rak", "CLOUD", "OTC", 250_000, "Pemasangan server pelanggan ke rak, per unit."),
    ("DMO-MNG-M", "Jasa Pengelolaan Jaringan · Level Middle", "MANAGED", "MRC", 2_000_000, "Maks. 10 perangkat."),
    ("DMO-MNG-L", "Jasa Pengelolaan Jaringan · Level Large", "MANAGED", "MRC", 4_500_000, "Maks. 25 perangkat."),
    ("DMO-PRJ", "Proyek implementasi jaringan kantor", "MANAGED", "OTC", 75_000_000, "Desain, penggelaran kabel, perangkat, dan konfigurasi sampai serah terima."),
];

/// One subscription of a demo customer: products (code, qty) and how far the order has come.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    /// Quotation awaiting approval.
    QuotePending,
    /// Quotation sent, not yet accepted.
    QuoteSent,
    /// Accepted; subscription form being filled in.
    FormDraft,
    /// Subscription form awaiting approval.
    FormPending,
    /// Signed; installation invoice issued, work order assigned.
    Installing,
    /// Activation report signed, trial running.
    Trial,
    /// Live: handover signed, MSA, monthly invoices.
    Live,
}

struct Company {
    name: &'static str,
    ent: bool,
    city: &'static str,
    province: &'static str,
    business: &'static str,
    status: &'static str,
    orders: &'static [(&'static [(&'static str, i64)], Stage, i32)],
}

const COMPANIES: &[Company] = &[
    Company { name: "DEMO PT Nusantara Data Prima", ent: true, city: "Jakarta Utara", province: "DKI Jakarta", business: "Teknologi Informasi", status: "VERIFIED",
        orders: &[(&[("DMO-IDD200", 1), ("DMO-INS", 1)], Stage::Live, -9), (&[("DMO-VPS8", 2), ("DMO-INSRAK", 2)], Stage::Live, -5)] },
    Company { name: "DEMO PT Sinar Logistik Indonesia", ent: true, city: "Bekasi", province: "Jawa Barat", business: "Logistik", status: "VERIFIED",
        orders: &[(&[("DMO-IDD100", 1), ("DMO-INS", 1)], Stage::Live, -7)] },
    Company { name: "DEMO PT Garuda Media Kreatif", ent: true, city: "Jakarta Selatan", province: "DKI Jakarta", business: "Media", status: "VERIFIED",
        orders: &[(&[("DMO-CLC1U", 4), ("DMO-INSRAK", 4)], Stage::Live, -11), (&[("DMO-MNG-M", 1)], Stage::Live, -3)] },
    Company { name: "DEMO PT Borneo Net Solusi", ent: true, city: "Balikpapan", province: "Kalimantan Timur", business: "Penyedia Jasa Internet", status: "VERIFIED",
        orders: &[(&[("DMO-IPT1G", 2), ("DMO-XC", 1)], Stage::Live, -6)] },
    Company { name: "DEMO PT Mitra Retail Sejahtera", ent: true, city: "Tangerang", province: "Banten", business: "Ritel", status: "VERIFIED",
        orders: &[(&[("DMO-IDD100", 1), ("DMO-INS", 1)], Stage::Trial, -1), (&[("DMO-L2-100", 1)], Stage::QuoteSent, 0)] },
    Company { name: "DEMO PT Arunika Klinik Group", ent: true, city: "Bandung", province: "Jawa Barat", business: "Kesehatan", status: "VERIFIED",
        orders: &[(&[("DMO-IDD500", 1), ("DMO-INS", 1)], Stage::Installing, 0)] },
    Company { name: "DEMO PT Samudra Energi", ent: true, city: "Surabaya", province: "Jawa Timur", business: "Energi", status: "VERIFIED",
        orders: &[(&[("DMO-RACK", 1), ("DMO-INSRAK", 6)], Stage::Live, -4), (&[("DMO-MNG-L", 1)], Stage::FormPending, 0)] },
    Company { name: "DEMO PT Cakra Edukasi", ent: true, city: "Depok", province: "Jawa Barat", business: "Pendidikan", status: "VERIFIED",
        orders: &[(&[("DMO-IDD200", 1), ("DMO-INS", 1)], Stage::FormDraft, 0)] },
    Company { name: "DEMO PT Lintas Fintech", ent: true, city: "Jakarta Pusat", province: "DKI Jakarta", business: "Keuangan", status: "VERIFIED",
        orders: &[(&[("DMO-VPS4", 3)], Stage::Live, -2), (&[("DMO-IPT1G", 1), ("DMO-XC", 1)], Stage::QuotePending, 0)] },
    Company { name: "DEMO PT Kencana Properti", ent: true, city: "Jakarta Barat", province: "DKI Jakarta", business: "Properti", status: "SUSPENDED",
        orders: &[(&[("DMO-IDD100", 1), ("DMO-INS", 1)], Stage::Live, -8)] },
    // Verifikasi Dasar (KTP + NPWP saja), terdaftar baru: hanya bisa memesan Wise Managed.
    Company { name: "DEMO PT Prospek Jaya", ent: true, city: "Jakarta Timur", province: "DKI Jakarta", business: "Konsultan", status: "VERIFIED", orders: &[] },
    Company { name: "DEMO PT Harapan Baru Manufaktur", ent: true, city: "Cikarang", province: "Jawa Barat", business: "Manufaktur", status: "PENDING_VERIFICATION", orders: &[] },
    // Internet Partnership (satu sudah aktif, satu masih instalasi) dan proyek Wise Managed bertermin 50-30-20.
    Company { name: "DEMO PT Mandiri Akses Warga", ent: true, city: "Bekasi", province: "Jawa Barat", business: "Penyedia Jasa Internet", status: "VERIFIED",
        orders: &[(&[("DMO-PTN200", 1), ("DMO-INSPTN", 1)], Stage::Live, -3)] },
    Company { name: "DEMO PT Sahabat Net Lokal", ent: true, city: "Bogor", province: "Jawa Barat", business: "Penyedia Jasa Internet", status: "VERIFIED",
        orders: &[(&[("DMO-PTN200", 1), ("DMO-INSPTN", 1)], Stage::Installing, 0)] },
    Company { name: "DEMO PT Graha Industri Terpadu", ent: true, city: "Karawang", province: "Jawa Barat", business: "Manufaktur", status: "VERIFIED",
        orders: &[(&[("DMO-PRJ", 1)], Stage::Live, -4)] },
    Company { name: "DEMO Budi Santoso", ent: false, city: "Jakarta Timur", province: "DKI Jakarta", business: "", status: "VERIFIED",
        orders: &[(&[("DMO-VPS4", 1)], Stage::Live, -6)] },
    Company { name: "DEMO Sari Wulandari", ent: false, city: "Bogor", province: "Jawa Barat", business: "", status: "VERIFIED",
        orders: &[(&[("DMO-CLC1U", 1), ("DMO-INSRAK", 1)], Stage::Live, -3)] },
    Company { name: "DEMO Andi Pratama", ent: false, city: "Bekasi", province: "Jawa Barat", business: "", status: "VERIFIED",
        orders: &[(&[("DMO-VPS8", 1)], Stage::QuoteSent, 0)] },
    Company { name: "DEMO Rina Kusuma", ent: false, city: "Jakarta Selatan", province: "DKI Jakarta", business: "", status: "PENDING_VERIFICATION", orders: &[] },
];

const PEOPLE: &[&str] = &[
    "Ahmad Fauzi", "Dewi Lestari", "Rudi Hartono", "Maya Sari", "Hendra Wijaya", "Putri Ayu", "Agus Salim", "Nina Marlina", "Fajar Nugroho", "Lina Hapsari",
    "Bayu Saputra", "Indah Permata", "Yoga Pratama", "Ratna Dewi", "Dimas Aditya", "Siska Amelia", "Rizky Ramadhan", "Wulan Sari", "Teguh Santoso", "Citra Kirana",
];
const STREETS: &[&str] = &["Jl. Melati No. 7", "Jl. Gatot Subroto Kav. 21", "Jl. Ahmad Yani No. 115", "Jl. Sudirman No. 45", "Jl. Pemuda No. 3", "Jl. Diponegoro No. 88", "Jl. Raya Bogor Km. 24", "Jl. Merdeka No. 12"];

pub async fn run(state: &AppState, password: Option<String>, remove_only: bool) -> Result<()> {
    if remove_only {
        let n = remove(state).await?;
        println!("Demo data removed ({n} demo customer(s)).");
        return Ok(());
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE email LIKE '%' || $1)").bind(DOMAIN).fetch_one(&state.db).await?;
    if exists {
        bail!("demo data already exists; run `wise-zone seed-demo --remove` first");
    }
    let admin: Option<Uuid> = sqlx::query_scalar("SELECT user_id FROM user_roles WHERE role = 'direktur' ORDER BY id LIMIT 1").fetch_optional(&state.db).await?;
    let Some(admin) = admin else { bail!("create a superuser first (wise-zone create-superuser --email …)") };
    let password = match password.filter(|p| !p.is_empty()) {
        Some(p) => {
            if let Some(m) = crate::util::password_problem(&p) {
                bail!("{m}");
            }
            p
        }
        None => format!("Demo{}a", &crate::security::random_hex(6)),
    };
    let hash = crate::security::hash_password(password.clone()).await?;
    let started = Utc::now();
    let today = crate::routes::staff::local_today(state);
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let placeholder = demo_pdf();

    // ── Staff
    let staff_def = [
        ("dewi.sales", "Dewi Anggraini", "STAFF", vec!["SALES"]),
        ("bima.sales", "Bima Prakoso", "MANAGER", vec!["SALES", "NOC"]),
        ("rina.finance", "Rina Puspita", "STAFF", vec!["FINANCE"]),
        ("tono.noc", "Tono Sugiarto", "STAFF", vec!["NOC"]),
        ("agus.noc", "Agus Setiawan", "STAFF", vec!["NOC"]),
        ("lukas.procurement", "Lukas Hidayat", "STAFF", vec!["PROCUREMENT"]),
        ("citra.cto", "Citra Maharani", "CLEVEL", vec![]),
    ];
    let mut staff = std::collections::HashMap::new();
    for (login, name, level, divs) in &staff_def {
        let divs: Vec<String> = divs.iter().map(|d| d.to_string()).collect();
        let id: Uuid = sqlx::query_scalar("INSERT INTO users (email, password_hash, full_name, staff_level, divisions, email_notifications) VALUES ($1, $2, $3, $4, $5, false) RETURNING id")
            .bind(format!("{login}{DOMAIN}"))
            .bind(&hash)
            .bind(name)
            .bind(level)
            .bind(&divs)
            .fetch_one(&state.db)
            .await?;
        for r in crate::auth::derived_roles(level, &divs) {
            sqlx::query("INSERT INTO user_roles (user_id, role) VALUES ($1, $2::app_role) ON CONFLICT DO NOTHING").bind(id).bind(r).execute(&state.db).await?;
        }
        staff.insert(*login, id);
    }
    let sales = [staff["dewi.sales"], staff["bima.sales"]];
    let finance = staff["rina.finance"];
    let techs = [staff["tono.noc"], staff["agus.noc"]];

    // ── Catalogue
    let mut categories = std::collections::HashMap::new();
    for (line, name) in [("NETWORK", "DEMO Internet & Transit"), ("CLOUD", "DEMO Cloud & Colocation"), ("MANAGED", "DEMO Managed Service")] {
        let kept: Option<Uuid> = sqlx::query_scalar("SELECT id FROM product_categories WHERE service_line = $1::service_line AND name = $2").bind(line).bind(name).fetch_optional(&state.db).await?;
        let id: Uuid = match kept {
            Some(id) => id,
            None => sqlx::query_scalar("INSERT INTO product_categories (service_line, name) VALUES ($1::service_line, $2) RETURNING id").bind(line).bind(name).fetch_one(&state.db).await?,
        };
        categories.insert(line, id);
    }
    let mut products = std::collections::HashMap::new();
    for (code, name, line, kind, price, desc) in PRODUCTS {
        let pcat = match (*line, *kind) {
            ("CLOUD", "MRC") if name.contains("Colocation") => "COLOCATION",
            ("CLOUD", "MRC") => "CLOUD_SERVER",
            ("NETWORK", "MRC") => "DEDICATED_INTERNET",
            _ => "OTHER",
        };
        let charge = if *kind == "MRC" { "MONTHLY" } else { "ONE_TIME" };
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO products (code, name, category, description, unit_price, setup_fee, is_active, service_line, category_id, charge_type, is_public)
             VALUES ($1, $2, $3::product_category, $4, $5, 0, true, $6::service_line, $7, $8::charge_type, true)
             ON CONFLICT (code) DO UPDATE SET name = EXCLUDED.name, unit_price = EXCLUDED.unit_price, category_id = EXCLUDED.category_id, is_active = true, is_public = true
             RETURNING id",
        )
        .bind(code)
        .bind(name)
        .bind(pcat)
        .bind(desc)
        .bind(price)
        .bind(line)
        .bind(categories[line])
        .bind(charge)
        .fetch_one(&state.db)
        .await?;
        products.insert(*code, (id, *name, *line, *kind, *price));
    }

    // ── Customers and their orders
    let mut counts = (0, 0, 0, 0, 0);
    let mut live_services: Vec<(Uuid, Uuid, Uuid)> = Vec::new(); // (customer, customer user, service)
    for (ci, co) in COMPANIES.iter().enumerate() {
        let slug: String = co.name.trim_start_matches("DEMO ").to_lowercase().split_whitespace().filter(|w| *w != "pt").collect::<Vec<_>>().join(".");
        let email = format!("{slug}{DOMAIN}");
        let director = PEOPLE[ci % PEOPLE.len()];
        let full = co.name.trim_start_matches("DEMO ");
        let user_id: Uuid = sqlx::query_scalar("INSERT INTO users (email, password_hash, full_name, email_notifications) VALUES ($1, $2, $3, false) RETURNING id")
            .bind(&email)
            .bind(&hash)
            .bind(if co.ent { director } else { full })
            .fetch_one(&state.db)
            .await?;
        sqlx::query("INSERT INTO user_roles (user_id, role) VALUES ($1, 'client')").bind(user_id).execute(&state.db).await?;
        let street = *rng.pick(STREETS);
        let address = format!("{street}, {}", co.city);
        let phone = format!("021-{}", rng.range(4_000_000, 8_999_999));
        let mobile = format!("0812{}", rng.range(10_000_000, 99_999_999));
        let basic = co.name == "DEMO PT Prospek Jaya";
        let created = if basic { today } else { today - Duration::days(rng.range(200, 400)) };
        let verified = matches!(co.status, "VERIFIED" | "SUSPENDED");
        let customer_id: Uuid = sqlx::query_scalar(
            "INSERT INTO customers (user_id, customer_code, customer_type, status, company_name, npwp_number, nib_number, kemenkumham_sk, kemenkumham_sk_date,
                director_name, director_ktp_number, full_name, ktp_number, verified_email, verified_at, verified_by, created_at, address, phone, website,
                akta_pendirian_no, akta_pendirian_date, akta_pendirian_notary, no_akta_perubahan, director_birth_place, director_birth_date,
                director_ktp_address, director_position, director_phone, director_email, city, province, postal_code, business_type, company_group, org_level, billing_address)
             VALUES ($1, '', $2::customer_type, $3::customer_status, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19,
                $20, $21, $22, true, $23, $24, $25, $26, $27, $28, $29, $30, $31, $32, $33, $34, $35)
             RETURNING id",
        )
        .bind(user_id)
        .bind(if co.ent { "ENT" } else { "IND" })
        .bind(co.status)
        .bind(co.ent.then(|| full.to_string()))
        .bind(co.ent.then(|| format!("0{}.{}.{}.{}-{}.000", rng.range(1, 9), rng.range(100, 999), rng.range(100, 999), rng.range(1, 9), rng.range(100, 999))))
        .bind(co.ent.then(|| format!("91200{}", rng.range(10_000_000, 99_999_999))))
        .bind(co.ent.then(|| format!("AHU-00{}.AH.01.01.Tahun 2019", rng.range(10_000, 99_999))))
        .bind(co.ent.then(|| NaiveDate::from_ymd_opt(2019, 3, 20).expect("date")))
        .bind(co.ent.then(|| director.to_string()))
        .bind(co.ent.then(|| "[NOMOR IDENTITAS]".to_string()))
        .bind((!co.ent).then(|| full.to_string()))
        .bind((!co.ent).then(|| "[NOMOR IDENTITAS]".to_string()))
        .bind(&email)
        .bind(verified.then(|| at(created + Duration::days(2), 10)))
        .bind(verified.then_some(admin))
        .bind(at(created, 9))
        .bind(&address)
        .bind(&phone)
        .bind(co.ent.then(|| format!("{}.co.id", slug.replace('.', ""))))
        .bind(co.ent.then(|| format!("{}", rng.range(1, 40))))
        .bind(co.ent.then(|| NaiveDate::from_ymd_opt(2015, 2, 10).expect("date")))
        .bind(co.ent.then(|| "Ahmad Fauzi, S.H., M.Kn.".to_string()))
        .bind(co.ent.then(|| co.city.to_string()))
        .bind(co.ent.then(|| NaiveDate::from_ymd_opt(1980 + rng.range(0, 15) as i32, rng.range(1, 12) as u32, rng.range(1, 28) as u32).expect("date")))
        .bind(co.ent.then(|| address.clone()))
        .bind(co.ent.then(|| "Direktur".to_string()))
        .bind(&mobile)
        .bind(co.ent.then(|| format!("{}{DOMAIN}", director.to_lowercase().replace(' ', "."))))
        .bind(co.city)
        .bind(co.province)
        .bind(format!("{}", rng.range(10_110, 17_530)))
        .bind((!co.business.is_empty()).then(|| co.business.to_string()))
        .bind(co.ent.then(|| "-".to_string()))
        .bind(co.ent.then(|| "Kantor Pusat".to_string()))
        .bind(&address)
        .fetch_one(&state.db)
        .await?;
        counts.0 += 1;
        // Contacts (Keuangan, Administrasi, Legal, Teknis) for companies; one contact for persons.
        let kinds: &[(&str, &str)] = if co.ent {
            &[("BILLING", "Supervisor Keuangan"), ("ADMIN", "Staf Umum"), ("LEGAL", "Staf Legal"), ("TECHNICAL", "Manajer TI")]
        } else {
            &[("BILLING", "Pemilik")]
        };
        for (k, (kind, position)) in kinds.iter().enumerate() {
            let person = if co.ent { PEOPLE[(ci * 3 + k + 5) % PEOPLE.len()] } else { full };
            let mail = if co.ent { format!("{}.{}{DOMAIN}", kind.to_lowercase(), slug) } else { email.clone() };
            sqlx::query("INSERT INTO customer_contacts (customer_id, contact_type, name, email, phone, position) VALUES ($1, $2::contact_type, $3, $4, $5, $6)")
                .bind(customer_id)
                .bind(kind)
                .bind(person)
                .bind(mail)
                .bind(format!("0813{}", rng.range(10_000_000, 99_999_999)))
                .bind(position)
                .execute(&state.db)
                .await?;
        }
        // Verification documents (one placeholder PDF each).
        let docs: &[&str] = if basic { &["KTP_DIRECTOR", "NPWP"] } else if co.ent { &["KTP_DIRECTOR", "NPWP", "AKTA", "SK_KEMENKUMHAM", "NIB"] } else { &["KTP"] };
        for d in docs {
            let up = crate::storage::Upload { field: "file".into(), file_name: format!("{}-contoh.pdf", d.to_lowercase()), bytes: placeholder.clone() };
            let st = state.storage.save(customer_id, &up).await.map_err(|e| anyhow::anyhow!(e))?;
            sqlx::query(
                "INSERT INTO legal_documents (customer_id, doc_type, storage_path, original_name, mime_type, file_size, status, reviewed_by, reviewed_at)
                 VALUES ($1, $2::legal_doc_type, $3, $4, 'application/pdf', $5, $6::legal_doc_status, $7, $8)",
            )
            .bind(customer_id)
            .bind(d)
            .bind(&st.path)
            .bind(&up.file_name)
            .bind(st.size as i64)
            .bind(if verified { "VERIFIED" } else { "PENDING" })
            .bind(verified.then_some(admin))
            .bind(verified.then(|| at(created + Duration::days(2), 10)))
            .execute(&state.db)
            .await?;
        }

        for (oi, (lines, stage, months_ago)) in co.orders.iter().enumerate() {
            let line = products[lines[0].0].2;
            let seller = sales[(ci + oi) % 2];
            let start = add_months(first_of_month(today), *months_ago) + Duration::days(rng.range(3, 20));
            let quote_date = if *months_ago == 0 { today - Duration::days(rng.range(1, 10)) } else { start - Duration::days(rng.range(14, 30)) };
            let items: Vec<(&str, Decimal, i64, &str)> = lines
                .iter()
                .map(|(code, qty)| {
                    let p = products[code];
                    (p.1, Decimal::from(*qty), p.4, if p.3 == "MRC" { "MRC" } else { "OTC" })
                })
                .collect();
            let plain: Vec<Line> = items.iter().map(|(d, q, p, _)| Line { description: d.to_string(), quantity: *q, unit_price: *p }).collect();
            let partnership = lines[0].0 == "DMO-PTN200";
            let project = lines[0].0 == "DMO-PRJ";
            let exempt = if partnership { items.iter().filter(|i| i.3 == "MRC").map(|(_, q, p, _)| Line { description: String::new(), quantity: *q, unit_price: *p }.amount()).sum() } else { 0 };
            let t = calc::compute_totals_exempt(&plain, exempt, co.ent);
            let quote_status = match stage {
                Stage::QuotePending => "PENDING_APPROVAL",
                _ => "SENT",
            };
            let accepted = !matches!(stage, Stage::QuotePending | Stage::QuoteSent);
            let qid: Uuid = sqlx::query_scalar(
                "INSERT INTO billing_documents (doc_type, customer_id, status, issue_date, due_date, subtotal, dpp, vat, stamp_duty, total, created_by, approved_by, approved_at,
                    created_at, service_line, sent_at, accepted_at, accepted_via, accepted_name, payment_terms)
                 VALUES ('QUO', $1, $2::billing_doc_status, $3, $4, $5, $6, $7, 0, $8, $9, $10, $11, $11, $12::service_line, $13, $14, $15, $16, 'FULL') RETURNING id",
            )
            .bind(customer_id)
            .bind(quote_status)
            .bind(quote_date)
            .bind(quote_date + Duration::days(14))
            .bind(t.subtotal)
            .bind(t.dpp)
            .bind(t.vat)
            .bind(t.total)
            .bind(seller)
            .bind((quote_status != "PENDING_APPROVAL").then_some(admin))
            .bind(at(quote_date, 10))
            .bind(line)
            .bind((quote_status == "SENT").then(|| at(quote_date, 11)))
            .bind(accepted.then(|| at(quote_date + Duration::days(2), 14)))
            .bind(accepted.then_some("PORTAL"))
            .bind(accepted.then(|| if co.ent { director.to_string() } else { full.to_string() }))
            .fetch_one(&state.db)
            .await?;
            for (k, (d, q, p, kind)) in items.iter().enumerate() {
                let amount = Line { description: String::new(), quantity: *q, unit_price: *p }.amount();
                sqlx::query("INSERT INTO billing_items (document_id, description, quantity, unit_price, amount, sort_order, line_kind) VALUES ($1, $2, $3, $4, $5, $6, $7::line_kind)")
                    .bind(qid)
                    .bind(d)
                    .bind(q)
                    .bind(p)
                    .bind(amount)
                    .bind(k as i32)
                    .bind(kind)
                    .execute(&state.db)
                    .await?;
            }
            counts.1 += 1;
            if !accepted {
                continue;
            }
            // Subscription form.
            let coords = format!("-6.{:06}, 106.{:06}", rng.range(100_000, 399_999), rng.range(700_000, 999_999));
            let site_pic = PEOPLE[(ci * 3 + 8) % PEOPLE.len()];
            let mut data = json!({
                "install_address": format!("{address}\nGedung Utama Lt. {}", rng.range(1, 12)),
                "site_pic": site_pic, "site_phone": format!("0812{}", rng.range(10_000_000, 99_999_999)), "site_coords": coords,
                "install_date": start.format("%Y-%m-%d").to_string(), "install_time": "10:00", "otc_terms": "FULL", "otc_custom": "", "otc_interval": "30", "otc_due_date": ""
            });
            if line == "NETWORK" {
                let transit = lines[0].0 == "DMO-IPT1G";
                let m = data.as_object_mut().expect("object");
                for (k, v) in [
                    ("tech_ip_mode", "Routing"), ("tech_jumbo", if transit { "Ya" } else { "Tidak" }), ("tech_mtu", if transit { "9000" } else { "1500" }), ("tech_ipv6", "Tidak"),
                    ("site_name", "Kantor Pusat"), ("site_building", "Gedung Utama, Lt. 2, Ruang Server"), ("site_device", "Rak, sisa 2U"),
                    ("site_hours", "Senin–Jumat, 08.00–17.00"), ("site_rules", "Surat izin kerja dan ID teknisi"),
                    ("tech_routing", if transit { "BGP" } else { "Static" }), ("tech_vlan", "101"), ("tech_port", if transit { "Tagged" } else { "Untagged" }),
                ] {
                    m.insert(k.into(), v.into());
                }
                if transit {
                    m.insert("bgp_asn".into(), format!("AS645{:02}", rng.range(0, 99)).into());
                    m.insert("bgp_prefix".into(), "203.0.113.0/24".into());
                    m.insert("term_ix".into(), "CYBER1, Jakarta Selatan".into());
                }
            }
            if partnership || project {
                let m = data.as_object_mut().expect("object");
                m.insert("flow".into(), if partnership { "PARTNERSHIP" } else { "PROJECT" }.into());
                m.insert("contract_months".into(), "12".into());
                if partnership {
                    m.insert("bhp_pct".into(), "0,5".into());
                    m.insert("uso_pct".into(), "1,25".into());
                }
                if project {
                    m.insert("otc_terms".into(), "STAGED".into());
                }
            }
            let form_status = match stage {
                Stage::FormDraft => "DRAFT",
                Stage::FormPending => "PENDING_APPROVAL",
                _ => "SIGNED",
            };
            let signed = form_status == "SIGNED";
            let signer = if co.ent { director.to_string() } else { full.to_string() };
            let fab = insert_doc(state, "FAB", customer_id, Some(qid), line, form_status, &data, None, admin, signed.then_some((user_id, signer.as_str())), quote_date + Duration::days(3)).await?;
            counts.2 += 1;
            if !signed {
                continue;
            }
            // Installation invoice (one-time fees), paid unless the order is still installing.
            let otc: Vec<Line> = items.iter().filter(|i| i.3 != "MRC").map(|(d, q, p, _)| Line { description: d.to_string(), quantity: *q, unit_price: *p }).collect();
            let fab_no: String = sqlx::query_scalar("SELECT doc_number FROM service_docs WHERE id = $1").bind(fab).fetch_one(&state.db).await?;
            if project {
                // Termin 50-30-20: setelah SOF, setelah SPK terbit, setelah SHC.
                let total: i64 = otc.iter().map(Line::amount).sum();
                for (n, pct) in [(1i16, 50i64), (2, 30), (3, 20)] {
                    let issue = quote_date + Duration::days(4 + (n as i64 - 1) * 12);
                    let l = [Line { description: format!("{} — termin {n}/3 ({pct}%)", items[0].0), quantity: Decimal::ONE, unit_price: total * pct / 100 }];
                    insert_invoice(state, customer_id, co.ent, line, &l, issue, issue + Duration::days(14), &format!("OTC {fab_no}."), (n < 3).then(|| issue + Duration::days(rng.range(2, 8))), finance, Some((fab, n)), false, false).await?;
                    counts.3 += 1;
                }
                let msa = json!({ "contract_months": "12", "start_date": start.format("%Y-%m-%d").to_string() });
                insert_doc(state, "PKS", customer_id, Some(qid), line, "SIGNED", &msa, Some(fab), admin, Some((user_id, signer.as_str())), quote_date + Duration::days(6)).await?;
            } else if !otc.is_empty() {
                let issue = quote_date + Duration::days(4);
                let paid = *stage != Stage::Installing;
                insert_invoice(state, customer_id, co.ent, line, &otc, issue, issue + Duration::days(14), &format!("OTC {fab_no}."), paid.then(|| issue + Duration::days(rng.range(2, 10))), finance, Some((fab, 1)), false, false).await?;
                counts.3 += 1;
            }
            // Work order (not for Wise Cloud, which is activated without one).
            if line != "CLOUD" {
                let done = *stage != Stage::Installing;
                let tech = techs[ci % 2];
                let wo: Uuid = sqlx::query_scalar(
                    "INSERT INTO work_orders (ba_id, customer_id, executor, scheduled_at, site_address, site_pic, site_phone, instructions, status, report_notes, device_sn, device_ip,
                        started_at, arrived_at, completed_at, completed_by, created_by, site_coords, checklist, materials)
                     VALUES ($1, $2, 'TEKNISI', $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $12, $13, $14, $15, $16, $17, $18) RETURNING id",
                )
                .bind(fab)
                .bind(customer_id)
                .bind(at(start, 10))
                .bind(data["install_address"].as_str().unwrap_or_default().replace('\n', ", "))
                .bind(site_pic)
                .bind(data["site_phone"].as_str().unwrap_or_default())
                .bind("Tarik kabel dari ODP, pasang ONT di ruang server, uji layanan bersama PIC lokasi.")
                .bind(if done { "DONE" } else { "ASSIGNED" })
                .bind(done.then_some("Instalasi selesai, layanan normal."))
                .bind(done.then(|| format!("ZTE{}", rng.range(100_000, 999_999))))
                .bind(done.then_some("10.10.0.1"))
                .bind(done.then(|| at(start, 10)))
                .bind(done.then(|| at(start, 14)))
                .bind(done.then_some(tech))
                .bind(staff["bima.sales"])
                .bind(&coords)
                .bind(vec!["Tarik kabel drop dari ODP".to_string(), "Pasang dan terminasi perangkat".to_string(), "Uji layanan bersama PIC lokasi".to_string()])
                .bind(json!([{ "name": "Kabel drop fiber 1 core", "qty": "80 m", "sn": "" }, { "name": "ONT", "qty": "1", "sn": "" }]))
                .fetch_one(&state.db)
                .await?;
                sqlx::query("INSERT INTO work_order_assignees (work_order_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING").bind(wo).bind(tech).execute(&state.db).await.ok();
            }
            if *stage == Stage::Installing {
                continue;
            }
            // Activation report (SAC) and, after the trial, handover report (SHC).
            let trial = if line == "NETWORK" && !partnership { 7 } else { 0 };
            let mut sac_data = json!({ "activation_date": start.format("%Y-%m-%d").to_string(), "trial_days": trial.to_string(), "trial_until": (start + Duration::days(trial)).format("%Y-%m-%d").to_string(),
                "service_detail": "", "device_sn": "", "device_ip": "", "bandwidth": "", "public_ip": "", "vlan": "" });
            if partnership {
                sac_data["flow"] = "PARTNERSHIP".into();
            }
            for (k, v) in sac_fields(line, items[0].0, &address, &coords, site_pic, ci) {
                sac_data[k] = v.into();
            }
            // Proyek tidak memakai SAC: langsung serah terima (SHC).
            if !project {
                insert_doc(state, "BAA", customer_id, Some(qid), line, "SIGNED", &sac_data, Some(fab), admin, Some((user_id, signer.as_str())), start).await?;
            }
            let live = *stage == Stage::Live;
            let shc_day = start + Duration::days(trial);
            if (line == "NETWORK" && !partnership) || project {
                let shc_data = json!({ "handover_date": shc_day.format("%Y-%m-%d").to_string(), "trial_notes": "", "serial_numbers": "", "auto_signed": if (ci % 2) == 0 { "1" } else { "" },
                    "customer_po": format!("PO-DEMO-{:04}", ci + 1), "ticket_no": format!("TKT-DEMO-{:04}", ci + 1), "capacity_ok": "PASS", "device_ok": "PASS", "cable_ok": "PASS",
                    "facilities": "Rak U1-U4\nListrik A dan B\nPort fiber\nKartu akses" });
                let mut shc_data = shc_data;
                if project {
                    shc_data["serial_numbers"] = "Router inti|1|SN-DEMO-RTR1|12 bulan\nSwitch akses 24 port|4|SN-DEMO-SW4|12 bulan\nAccess point|8|SN-DEMO-AP8|12 bulan".into();
                    shc_data["trial_notes"] = "Penggelaran kabel dan penataan rak|Selesai\nKonfigurasi jaringan dan uji sambungan|Selesai".into();
                }
                insert_doc(state, "BAST", customer_id, Some(qid), line, if live { "SIGNED" } else { "DRAFT" }, &shc_data, Some(fab), admin, live.then_some((user_id, signer.as_str())), shc_day).await?;
            }
            // Services: active from the activation (Cloud/Managed) or handover (Network) date.
            let billing_from = if line == "NETWORK" { shc_day } else { start };
            for (d, q, p, kind) in items.iter().filter(|i| i.3 == "MRC") {
                let qn = q.normalize();
                let name = if *q == Decimal::ONE { d.to_string() } else { format!("{d} × {qn}") };
                let price = Line { description: String::new(), quantity: *q, unit_price: *p }.amount();
                let _ = kind;
                let status = if co.status == "SUSPENDED" { "SUSPENDED" } else if live || line != "NETWORK" { "ACTIVE" } else { "PENDING_ACTIVATION" };
                let sid: Uuid = sqlx::query_scalar(
                    "INSERT INTO user_services (customer_id, service_code, product_id, service_name, status, billing_cycle, unit_price, setup_fee, setup_billed, service_line, quotation_id,
                        activated_at, suspended_at, next_invoice_date, contract_months, contract_end, ip_addresses, vlan, rack, u_position)
                     VALUES ($1, 'AUTO', $2, $3, $4::service_status, 'MONTHLY', $5, 0, true, $6::service_line, $7, $8, $9, $10, 12, $11, $12, $13, $14, $15) RETURNING id",
                )
                .bind(customer_id)
                .bind(products.values().find(|v| v.1 == *d).map(|v| v.0))
                .bind(&name)
                .bind(status)
                .bind(price)
                .bind(line)
                .bind(qid)
                .bind((status != "PENDING_ACTIVATION").then(|| at(billing_from, 10)))
                .bind((status == "SUSPENDED").then(|| at(today - Duration::days(5), 9)))
                .bind(add_months(first_of_month(today), 1))
                .bind(add_months(first_of_month(billing_from), 12) - Duration::days(1))
                .bind((line != "MANAGED").then(|| format!("103.{}.{}.{}/30", rng.range(10, 250), rng.range(0, 255), rng.range(0, 63) * 4)))
                .bind((line == "NETWORK").then(|| format!("{}", rng.range(100, 999))))
                .bind((line == "CLOUD").then(|| format!("DC1-R{:02}", rng.range(1, 20))))
                .bind((line == "CLOUD").then(|| format!("U{}", rng.range(1, 40))))
                .fetch_one(&state.db)
                .await?;
                counts.4 += 1;
                if status != "PENDING_ACTIVATION" {
                    live_services.push((customer_id, user_id, sid));
                }
                // Monthly invoices from the first full month to this month: older ones paid, the last one or two open.
                if status != "PENDING_ACTIVATION" {
                    let mut m = add_months(first_of_month(billing_from), 1);
                    let this = first_of_month(today);
                    while m <= this {
                        let open = m == this || (co.status == "SUSPENDED" && m >= add_months(this, -2)) || (ci % 4 == 1 && m == add_months(this, -1));
                        let mut lines_inv = Vec::new();
                        if m == add_months(first_of_month(billing_from), 1) && billing_from.day() > 1 {
                            let pr = calc::pro_rata(price, billing_from);
                            lines_inv.push(Line { description: format!("{name} — prorata {}–akhir bulan", billing_from.format("%d/%m")), quantity: Decimal::ONE, unit_price: pr });
                        }
                        lines_inv.push(Line { description: format!("{name} — {}", m.format("%m/%Y")), quantity: Decimal::ONE, unit_price: price });
                        let due_days = match line {
                            "CLOUD" => 7,
                            "MANAGED" => 21,
                            _ => 14,
                        };
                        let paid = (!open).then(|| m + Duration::days(rng.range(1, due_days)));
                        let inv = insert_invoice(state, customer_id, co.ent, line, &lines_inv, m, m + Duration::days(due_days), &format!("Tagihan bulanan {}.", m.format("%m/%Y")), paid, finance, None, true, partnership).await?;
                        sqlx::query("UPDATE billing_items SET service_id = $2 WHERE document_id = $1").bind(inv).bind(sid).execute(&state.db).await?;
                        counts.3 += 1;
                        m = add_months(m, 1);
                    }
                }
            }
            if partnership && live {
                let spk = json!({ "flow": "PARTNERSHIP", "contract_months": "12", "start_date": billing_from.format("%Y-%m-%d").to_string(),
                    "partner_area": format!("Kec. {} Barat dan sekitarnya", co.city), "partner_share": "Contoh: Rp 25.000 per pelanggan akhir aktif per bulan" });
                insert_doc(state, "SPKM", customer_id, Some(qid), line, "SIGNED", &spk, Some(fab), admin, Some((user_id, signer.as_str())), billing_from).await?;
            }
            if live && !partnership && !project {
                let msa = json!({ "contract_months": "12", "start_date": billing_from.format("%Y-%m-%d").to_string() });
                insert_doc(state, "PKS", customer_id, Some(qid), line, if ci % 3 == 0 { "APPROVED" } else { "SIGNED" }, &msa, Some(fab), admin, (ci % 3 != 0).then_some((user_id, signer.as_str())), billing_from + Duration::days(3)).await?;
            }
        }
    }

    // ── Prospects with quotations
    let prospects = [
        ("DEMO PT Angkasa Travel", "ENT", "OPEN", Some("DMO-IDD100")),
        ("DEMO PT Bintang Kuliner", "ENT", "OPEN", Some("DMO-VPS4")),
        ("DEMO PT Delta Konstruksi", "ENT", "INVITED", Some("DMO-IDD200")),
        ("DEMO PT Eka Farma", "ENT", "OPEN", None),
        ("DEMO Yudi Hermawan", "IND", "OPEN", Some("DMO-CLC1U")),
        ("DEMO PT Fortuna Gaming", "ENT", "OPEN", Some("DMO-IPT1G")),
    ];
    for (i, (name, kind, status, product)) in prospects.iter().enumerate() {
        let pid: Uuid = sqlx::query_scalar("INSERT INTO prospects (customer_type, name, email, phone, notes, status, created_by) VALUES ($1::customer_type, $2, $3, $4, $5, $6, $7) RETURNING id")
            .bind(kind)
            .bind(name)
            .bind(format!("prospek{}{DOMAIN}", i + 1))
            .bind(format!("0811{}", rng.range(10_000_000, 99_999_999)))
            .bind("Kontak dari pameran / referensi.")
            .bind(status)
            .bind(sales[i % 2])
            .fetch_one(&state.db)
            .await?;
        if let Some(code) = product {
            let p = products[code];
            let ent = *kind == "ENT";
            let l = [Line { description: p.1.into(), quantity: Decimal::ONE, unit_price: p.4 }];
            let t = calc::compute_totals(&l, ent);
            let issue = today - Duration::days(rng.range(1, 12));
            let st = if i % 3 == 1 { "PENDING_APPROVAL" } else { "SENT" };
            let qid: Uuid = sqlx::query_scalar(
                "INSERT INTO billing_documents (doc_type, prospect_id, status, issue_date, due_date, subtotal, dpp, vat, stamp_duty, total, created_by, approved_by, approved_at, service_line, sent_at)
                 VALUES ('QUO', $1, $2::billing_doc_status, $3, $4, $5, $6, $7, 0, $8, $9, $10, $11, $12::service_line, $13) RETURNING id",
            )
            .bind(pid)
            .bind(st)
            .bind(issue)
            .bind(issue + Duration::days(14))
            .bind(t.subtotal)
            .bind(t.dpp)
            .bind(t.vat)
            .bind(t.total)
            .bind(sales[i % 2])
            .bind((st == "SENT").then_some(admin))
            .bind((st == "SENT").then(|| at(issue, 10)))
            .bind(p.2)
            .bind((st == "SENT").then(|| at(issue, 11)))
            .fetch_one(&state.db)
            .await?;
            sqlx::query("INSERT INTO billing_items (document_id, description, quantity, unit_price, amount, sort_order, line_kind) VALUES ($1, $2, 1, $3, $3, 0, $4::line_kind)")
                .bind(qid)
                .bind(p.1)
                .bind(p.4)
                .bind(p.3)
                .execute(&state.db)
                .await?;
            counts.1 += 1;
        }
    }

    // ── Tickets
    let topics = [
        ("TECHNICAL", "Koneksi lambat sejak pagi", "Throughput turun ke sekitar 20 Mbps, mohon dicek.", "IN_PROGRESS"),
        ("TECHNICAL", "Link putus", "Link mati total sejak 09.15, lampu LOS merah.", "CLOSED"),
        ("BILLING", "Permintaan faktur pajak", "Mohon dikirim faktur pajak untuk bulan lalu.", "CLOSED"),
        ("GENERAL", "Tambah kontak teknis", "Kami ingin menambah satu kontak teknis.", "OPEN"),
        ("TECHNICAL", "Packet loss ke IIX", "Ada packet loss 5% ke arah IIX di jam sibuk.", "OPEN"),
        ("BILLING", "Konfirmasi pembayaran", "Sudah transfer, mohon dikonfirmasi.", "IN_PROGRESS"),
        ("TECHNICAL", "Permintaan reverse DNS", "Mohon set PTR untuk IP publik kami.", "CLOSED"),
        ("GENERAL", "Jadwal pemeliharaan", "Apakah ada jadwal pemeliharaan minggu ini?", "CLOSED"),
        ("TECHNICAL", "Latensi tinggi ke Singapura", "Latensi naik ke 60 ms sejak kemarin.", "IN_PROGRESS"),
        ("TECHNICAL", "Ganti perangkat ONT", "ONT sering restart sendiri.", "OPEN"),
    ];
    let mut tickets = 0;
    for (i, (cat, subject, desc, status)) in topics.iter().enumerate() {
        let Some((customer_id, user_id, sid)) = live_services.get(i % live_services.len().max(1)).copied() else { break };
        let suspended: bool = sqlx::query_scalar("SELECT status = 'SUSPENDED' FROM customers WHERE id = $1").bind(customer_id).fetch_one(&state.db).await?;
        if suspended && *cat == "TECHNICAL" {
            continue;
        }
        let opened = today - Duration::days(rng.range(0, 40));
        let tid: Uuid = sqlx::query_scalar(
            "INSERT INTO tickets (customer_id, created_by, category, subject, description, status, created_at, service_id) VALUES ($1, $2, $3::ticket_category, $4, $5, 'OPEN', $6, $7) RETURNING id",
        )
        .bind(customer_id)
        .bind(user_id)
        .bind(cat)
        .bind(subject)
        .bind(desc)
        .bind(at(opened, 9))
        .bind(sid)
        .fetch_one(&state.db)
        .await?;
        sqlx::query("INSERT INTO ticket_messages (ticket_id, author_id, is_staff, body, created_at) VALUES ($1, $2, false, $3, $4)").bind(tid).bind(user_id).bind(desc).bind(at(opened, 9)).execute(&state.db).await?;
        if *status != "OPEN" {
            sqlx::query("INSERT INTO ticket_messages (ticket_id, author_id, is_staff, body, created_at) VALUES ($1, $2, true, $3, $4)")
                .bind(tid)
                .bind(techs[i % 2])
                .bind(if *status == "CLOSED" { "Sudah kami tangani dan layanan normal kembali. Tiket kami tutup." } else { "Sedang kami cek, teknisi sudah ditugaskan." })
                .bind(at(opened, 11))
                .execute(&state.db)
                .await?;
            sqlx::query("UPDATE tickets SET status = $2::ticket_status WHERE id = $1").bind(tid).bind(status).execute(&state.db).await?;
        }
        tickets += 1;
    }

    // ── Vendors and purchase orders
    let vendors = [
        ("DEMO PT Transit Global Nusantara", "Rina Marlina", "Upstream IP transit"),
        ("DEMO PT Fiber Andalan", "Yusuf Hakim", "Sewa dark fiber & last mile"),
        ("DEMO CV Mitra Perangkat", "Doni Saputra", "Perangkat jaringan"),
        ("DEMO PT Data Center Cyber", "Sinta Wijaya", "Sewa rak data center"),
    ];
    let mut vendor_ids = Vec::new();
    for (i, (name, pic, note)) in vendors.iter().enumerate() {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO vendors (name, npwp, is_pkp, address, pic_name, email, phone, bank_name, bank_account_name, bank_account_no, payment_terms_days, notes)
             VALUES ($1, $2, true, $3, $4, $5, $6, 'Bank Contoh', $1, '[NOMOR REKENING]', 30, $7) RETURNING id",
        )
        .bind(name)
        .bind(format!("0{}.{}.{}.{}-{}.000", i + 1, rng.range(100, 999), rng.range(100, 999), rng.range(1, 9), rng.range(100, 999)))
        .bind(format!("{}, Jakarta", rng.pick(STREETS)))
        .bind(pic)
        .bind(format!("vendor{}{DOMAIN}", i + 1))
        .bind(format!("021-{}", rng.range(4_000_000, 8_999_999)))
        .bind(note)
        .fetch_one(&state.db)
        .await?;
        if *note == "Perangkat jaringan" {
            sqlx::query("UPDATE vendors SET vendor_type = 'GOODS' WHERE id = $1").bind(id).execute(&state.db).await?;
        }
        vendor_ids.push(id);
    }
    let pos: [(usize, &str, &str, &[(&str, i64, i64, &str, bool, &str)]); 7] = [
        (0, "PAID", "NETWORK", &[("IP Transit Full Route 1 Gbps", 1, 4_500_000, "OPEX", true, "Gbps")]),
        (0, "BILLED", "NETWORK", &[("IP Transit Full Route 1 Gbps", 1, 4_500_000, "OPEX", true, "Gbps"), ("Biaya registrasi", 1, 500_000, "OPEX", false, "pcs")]),
        (1, "RECEIVED", "NETWORK", &[("Sewa last mile 100 Mbps — Tangerang", 1, 1_800_000, "OPEX", true, "Mbps")]),
        (2, "SENT", "NETWORK", &[("ONT ZTE F670L", 10, 450_000, "CAPEX", false, "pcs"), ("Patch cord SC/UPC 3 m", 30, 25_000, "CAPEX", false, "pcs")]),
        (2, "APPROVED", "MANAGED", &[("Router MikroTik CCR2004", 2, 7_800_000, "HPP", false, "pcs")]),
        (3, "PENDING_APPROVAL", "CLOUD", &[("Sewa rak 42U — DC Cyber", 2, 9_500_000, "OPEX", true, "U")]),
        (1, "DRAFT", "NETWORK", &[("Dark fiber 2 core — Bekasi", 1, 6_000_000, "OPEX", true, "pcs")]),
    ];
    for (i, (v, status, line, items)) in pos.iter().enumerate() {
        let order = today - Duration::days(rng.range(3, 90));
        let subtotal: i64 = items.iter().map(|it| it.1 * it.2).sum();
        let t = calc::compute_totals(&[Line { description: String::new(), quantity: Decimal::ONE, unit_price: subtotal }], true);
        let approved = !matches!(*status, "DRAFT" | "PENDING_APPROVAL");
        let po: Uuid = sqlx::query_scalar(
            "INSERT INTO purchase_orders (vendor_id, status, service_line, order_date, delivery_date, payment_terms, attn, with_vat, subtotal, dpp, vat, total, approved_by, approved_name, approved_at,
                sent_at, received_at, vendor_invoice_no, vendor_invoice_date, vendor_invoice_amount, paid_at, paid_amount, created_by, delivery_location)
             VALUES ($1, $2, $3::service_line, $4, $5, '30 hari setelah faktur tagihan diterima', $6, true, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22) RETURNING id",
        )
        .bind(vendor_ids[*v])
        .bind(status)
        .bind(line)
        .bind(order)
        .bind(order + Duration::days(14))
        .bind(vendors[*v].1)
        .bind(t.subtotal)
        .bind(t.dpp)
        .bind(t.vat)
        .bind(t.total)
        .bind(approved.then_some(admin))
        .bind(approved.then_some("Direktur"))
        .bind(approved.then(|| at(order, 15)))
        .bind(matches!(*status, "SENT" | "RECEIVED" | "BILLED" | "PAID").then(|| at(order + Duration::days(1), 9)))
        .bind(matches!(*status, "RECEIVED" | "BILLED" | "PAID").then(|| at(order + Duration::days(10), 9)))
        .bind(matches!(*status, "BILLED" | "PAID").then(|| format!("INV/VND/{:04}", 100 + i)))
        .bind(matches!(*status, "BILLED" | "PAID").then(|| order + Duration::days(12)))
        .bind(matches!(*status, "BILLED" | "PAID").then_some(t.total))
        .bind((*status == "PAID").then(|| order + Duration::days(30)))
        .bind((*status == "PAID").then_some(t.total))
        .bind(staff["lukas.procurement"])
        .bind("Kantor NOC, Bekasi")
        .fetch_one(&state.db)
        .await?;
        for (k, (d, q, p, class, monthly, unit)) in items.iter().enumerate() {
            sqlx::query("INSERT INTO po_items (po_id, description, quantity, unit_price, amount, cost_class, monthly, sort_order, item_kind, unit) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)")
                .bind(po)
                .bind(d)
                .bind(Decimal::from(*q))
                .bind(p)
                .bind(q * p)
                .bind(class)
                .bind(monthly)
                .bind(k as i32)
                .bind(if *class == "OPEX" { "SERVICE" } else { "GOODS" })
                .bind(unit)
                .execute(&state.db)
                .await?;
        }
    }

    // Pesanan dari katalog (menunggu / disetujui / ditolak) dan permintaan layanan di luar katalog.
    let cust = |slug: &str| format!("{slug}{DOMAIN}");
    let preorders: [(&str, &str, i32, &str, &str, Option<&str>, i64); 6] = [
        ("nusantara.data.prima", "DMO-CLC1U", 2, "QUARTERLY", "PENDING_APPROVAL", None, 1),
        ("nusantara.data.prima", "DMO-IDD100", 1, "MONTHLY", "REJECTED", Some("Lokasi belum terjangkau jaringan serat optik kami."), 12),
        ("garuda.media.kreatif", "DMO-VPS4", 2, "MONTHLY", "PENDING_APPROVAL", None, 2),
        ("borneo.net.solusi", "DMO-IPT1G", 1, "ANNUALLY", "APPROVED", Some("Penawaran dikirim lewat email."), 6),
        ("budi.santoso", "DMO-VPS8", 1, "MONTHLY", "PENDING_APPROVAL", None, 0),
        ("prospek.jaya", "DMO-MNG-M", 1, "MONTHLY", "PENDING_APPROVAL", None, 0),
    ];
    for (slug, code, qty, cycle, status, note, days) in preorders {
        let row: Option<(Uuid, Uuid)> = sqlx::query_as("SELECT c.id, u.id FROM customers c JOIN users u ON u.id = c.user_id WHERE u.email = $1").bind(cust(slug)).fetch_optional(&state.db).await?;
        let pid: Option<Uuid> = sqlx::query_scalar("SELECT id FROM products WHERE code = $1").bind(code).fetch_optional(&state.db).await?;
        let (Some((cid, uid)), Some(pid)) = (row, pid) else { continue };
        let notes = match code { "DMO-CLC1U" => "Butuh 2 IP publik tambahan.", "DMO-MNG-M" => "Pengelolaan 8 perangkat di kantor pusat.", _ => "" };
        let _ = sqlx::query(
            "INSERT INTO pre_orders (customer_id, product_id, quantity, billing_cycle, notes, created_by, status, review_note, created_at)
             VALUES ($1, $2, $3, $4::billing_cycle, NULLIF($5, ''), $6, $7, $8, now() - make_interval(days => $9::int))",
        )
        .bind(cid).bind(pid).bind(qty).bind(cycle).bind(notes).bind(uid).bind(status).bind(note).bind(days as i32)
        .execute(&state.db)
        .await;
    }
    let inquiries: [(&str, &str, &str, &str, &str, &str, i64); 4] = [
        ("nusantara.data.prima", "NETWORK", "Internet dedicated 100 Mbps untuk kantor cabang, 2 IP publik", "Kelapa Gading, Jakarta Utara", "Januari 2027", "OPEN", 1),
        ("samudra.energi", "CLOUD", "Colocation 2 rak untuk DR site, daya 2×16A", "Surabaya", "Februari 2027", "OPEN", 3),
        ("cakra.edukasi", "MANAGED", "Pengelolaan Wi-Fi kampus ±40 access point", "Depok", "Semester genap 2027", "QUOTED", 9),
        ("lintas.fintech", "NETWORK", "Metro Ethernet antar-gedung 1 Gbps", "Jakarta Pusat", "Maret 2027", "REJECTED", 15),
    ];
    for (slug, line, need, loc, target, status, days) in inquiries {
        let row: Option<(Uuid, Uuid)> = sqlx::query_as("SELECT c.id, u.id FROM customers c JOIN users u ON u.id = c.user_id WHERE u.email = $1").bind(cust(slug)).fetch_optional(&state.db).await?;
        let Some((cid, uid)) = row else { continue };
        let _ = sqlx::query(
            "INSERT INTO service_inquiries (customer_id, created_by, service_line, need, location, target, status, review_note, created_at)
             VALUES ($1, $2, $3::service_line, $4, $5, $6, $7, $8, now() - make_interval(days => $9::int))",
        )
        .bind(cid).bind(uid).bind(line).bind(need).bind(loc).bind(target).bind(status)
        .bind((status == "REJECTED").then_some("Belum tersedia di area tersebut."))
        .bind(days as i32)
        .execute(&state.db)
        .await;
    }

    // Network monitors (names start with "DEMO ", no Uptime Kuma link) with 48 heartbeats each, assigned to every demo customer.
    let demo_customers: Vec<Uuid> = sqlx::query_scalar("SELECT c.id FROM customers c JOIN users u ON u.id = c.user_id WHERE u.email LIKE $1")
        .bind(format!("%{DOMAIN}"))
        .fetch_all(&state.db)
        .await?;
    let monitors = [("DEMO Core Switch DC-1", "Jakarta", "FACILITY", 4.0, None), ("DEMO Link Dedicated Kelapa Gading", "Kelapa Gading", "DEDICATED", 2.4, Some(30)), ("DEMO Transit IIX", "Jakarta", "TRANSIT", 7.1, None)];
    for (name, loc, cat, base, down_at) in monitors {
        let mid: Uuid = sqlx::query_scalar("INSERT INTO network_monitors (name, location, category, status, last_latency_ms, last_checked_at) VALUES ($1, $2, $3, 'UP', $4, now()) RETURNING id")
            .bind(name).bind(loc).bind(cat).bind(base).fetch_one(&state.db).await?;
        for i in 0..48i64 {
            let down = down_at == Some(i as usize);
            let status = if down { "DOWN" } else if down_at.map(|d| d + 1) == Some(i as usize) { "PENDING" } else { "UP" };
            sqlx::query("INSERT INTO monitor_heartbeats (monitor_id, status, latency_ms, checked_at) VALUES ($1, $2::monitor_status, $3, now() - make_interval(mins => $4::int))")
                .bind(mid).bind(status).bind((!down).then_some(base + (i % 5) as f64 * 0.3)).bind(((47 - i) * 30) as i32).execute(&state.db).await?;
        }
        for c in &demo_customers {
            sqlx::query("INSERT INTO monitor_assignments (monitor_id, customer_id) VALUES ($1, $2) ON CONFLICT DO NOTHING").bind(mid).bind(c).execute(&state.db).await?;
        }
    }

    // Nothing created here may be emailed (demo addresses, and staff notifications about demo records).
    sqlx::query("UPDATE notifications SET emailed_at = now() WHERE emailed_at IS NULL AND created_at >= $1").bind(started).execute(&state.db).await?;
    crate::util::audit(&state.db, None, Some("cli"), "demo.seeded", "system", None, Some(json!({ "customers": counts.0 }))).await?;

    println!("Demo data created:");
    println!("  {} customers, {} quotations, {} subscription forms, {} invoices, {} services, {tickets} tickets, {} vendors, {} purchase orders",
        counts.0, counts.1, counts.2, counts.3, counts.4, vendors.len(), pos.len());
    println!("  Demo logins (all use the same password):");
    for (login, name, level, _) in &staff_def {
        println!("    staff    {login}{DOMAIN}  ({name}, {level})");
    }
    println!("    customer nusantara.data.prima{DOMAIN}  (and every other DEMO customer: <name>{DOMAIN})");
    println!("  Password: {password}");
    println!("Remove everything again with: wise-zone seed-demo --remove");
    Ok(())
}

/// Inserts a service document (SOF/SAC/SHC/MSA); the number is assigned by the database.
#[allow(clippy::too_many_arguments)]
async fn insert_doc(
    state: &AppState,
    kind: &str,
    customer: Uuid,
    quotation: Option<Uuid>,
    line: &str,
    status: &str,
    data: &serde_json::Value,
    parent: Option<Uuid>,
    admin: Uuid,
    signed: Option<(Uuid, &str)>,
    day: NaiveDate,
) -> Result<Uuid> {
    let approved = matches!(status, "APPROVED" | "SIGNED");
    let auto = kind == "BAST" && data["auto_signed"] == "1";
    Ok(sqlx::query_scalar(
        "INSERT INTO service_docs (doc_kind, customer_id, quotation_id, service_line, status, data, parent_id, created_by, created_at, approved_by, approved_at, approved_name,
            signed_at, signed_via, signed_name, signed_by)
         VALUES ($1, $2, $3, $4::service_line, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16) RETURNING id",
    )
    .bind(kind)
    .bind(customer)
    .bind(quotation)
    .bind(line)
    .bind(status)
    .bind(sqlx::types::Json(data))
    .bind(parent)
    .bind(admin)
    .bind(at(day, 9))
    .bind(approved.then_some(admin))
    .bind(approved.then(|| at(day, 11)))
    .bind(approved.then_some("Direktur"))
    .bind(signed.map(|_| at(day, 15)))
    .bind(signed.map(|_| if auto { "AUTO" } else { "PORTAL" }))
    .bind(signed.map(|s| s.1.to_string()))
    .bind(signed.map(|s| s.0))
    .fetch_one(&state.db)
    .await?)
}

#[allow(clippy::too_many_arguments)]
async fn insert_invoice(
    state: &AppState,
    customer: Uuid,
    ent: bool,
    line: &str,
    lines: &[Line],
    issue: NaiveDate,
    due: NaiveDate,
    note: &str,
    paid: Option<NaiveDate>,
    finance: Uuid,
    source: Option<(Uuid, i16)>,
    recurring: bool,
    vat_free: bool,
) -> Result<Uuid> {
    let exempt = if vat_free { lines.iter().map(Line::amount).sum() } else { 0 };
    let t = calc::compute_totals_exempt(lines, exempt, ent);
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO billing_documents (doc_type, customer_id, status, issue_date, due_date, subtotal, dpp, vat, stamp_duty, total, notes, created_by, approved_by, approved_at,
            created_at, paid_at, is_recurring, service_line, source_doc_id, source_termin)
         VALUES ('INV', $1, $2::billing_doc_status, $3, $4, $5, $6, $7, 0, $8, $9, $10, $11, $12, $12, $13, $14, $15::service_line, $16, $17) RETURNING id",
    )
    .bind(customer)
    .bind(if paid.is_some() { "PAID" } else { "APPROVED" })
    .bind(issue)
    .bind(due)
    .bind(t.subtotal)
    .bind(t.dpp)
    .bind(t.vat)
    .bind(t.total)
    .bind(note)
    .bind(finance)
    .bind(finance)
    .bind(at(issue, 9))
    .bind(paid.map(|d| at(d, 13)))
    .bind(recurring)
    .bind(line)
    .bind(source.map(|s| s.0))
    .bind(source.map(|s| s.1))
    .fetch_one(&state.db)
    .await?;
    for (k, l) in lines.iter().enumerate() {
        sqlx::query("INSERT INTO billing_items (document_id, description, quantity, unit_price, amount, sort_order, line_kind) VALUES ($1, $2, $3, $4, $5, $6, $7::line_kind)")
            .bind(id)
            .bind(&l.description)
            .bind(l.quantity)
            .bind(l.unit_price)
            .bind(l.amount())
            .bind(k as i32)
            .bind(if recurring { "MRC" } else { "OTC" })
            .execute(&state.db)
            .await?;
    }
    Ok(id)
}

/// Isian teknis SAC contoh supaya dokumennya lengkap (alamat dokumentasi 192.0.2.0/24, serial contoh).
fn sac_fields(line: &str, service: &str, address: &str, coords: &str, pic: &str, n: usize) -> Vec<(&'static str, String)> {
    let mut v: Vec<(&'static str, String)> = vec![
        ("work_type", "Pasang baru".into()),
        ("customer_po", format!("PO-DEMO-{:04}", n + 1)),
        ("work_note", "Penarikan kabel, terminasi, konfigurasi perangkat, dan uji sambungan.".into()),
    ];
    match line {
        "NETWORK" => {
            v.extend([
                ("media", "Serat optik".to_string()), ("interface", "1000BASE-LX".into()), ("capacity", service.to_string()), ("route", "POP Wise Zone - lokasi pelanggan".into()),
                ("cpe_signal", "-19,2 dBm".into()), ("cable_length", "850 m".into()), ("loaned_devices", format!("Modem ONT|SN-DEMO-{n:04}|1|Ruang server")),
                ("b_address", address.to_string()), ("b_coords", coords.to_string()), ("b_room", "Ruang server Lt. 2".into()), ("b_device", "ONT".into()), ("b_sn", format!("SN-DEMO-{n:04}")),
                ("b_port", "GE1".into()), ("b_connector", "SC/UPC".into()), ("b_odp", "ODP-DEMO-01".into()), ("b_ip", format!("192.0.2.{}/30", n % 60 * 4 + 2)), ("b_pic", pic.to_string()),
                ("a_address", "POP Wise Zone Jakarta".into()), ("a_coords", "-6.210000, 106.820000".into()), ("a_room", "Rak POP".into()), ("a_device", "Switch agregasi".into()),
                ("a_sn", "SN-DEMO-POP".into()), ("a_port", "XG-0/1".into()), ("a_connector", "LC/UPC".into()), ("a_ip", format!("192.0.2.{}/30", n % 60 * 4 + 1)), ("a_pic", "NOC".into()),
            ]);
        }
        "CLOUD" => {
            v.extend([
                ("rack_dc", "DC Contoh Jakarta".to_string()), ("rack_room", "Data hall 1".into()), ("rack_no", "R05".into()), ("rack_u", "U12-U13".into()), ("rack_side", "Depan".into()),
                ("power_port", "PDU A12 / B12".into()), ("power_capacity", "2 x 16 A".into()), ("uplink", "1 Gbps".into()), ("access_list", pic.to_string()),
                ("rack_devices", format!("Server 1U - SN-DEMO-{n:04}")),
            ]);
        }
        _ => {}
    }
    for (value, std, ok, val, limit) in [
        ("test_optic", "test_optic_std", "test_optic_ok", "-18 dBm", ">= -25 dBm"),
        ("test_down", "test_down_std", "test_down_ok", "Sesuai kapasitas", ">= 95% kapasitas"),
        ("test_up", "test_up_std", "test_up_ok", "Sesuai kapasitas", ">= 95% kapasitas"),
        ("test_latency", "test_latency_std", "test_latency_ok", "3 ms", "<= 10 ms"),
        ("test_loss", "test_loss_std", "test_loss_ok", "0 %", "<= 0,1 %"),
    ] {
        if line == "NETWORK" {
            v.extend([(value, val.to_string()), (std, limit.to_string()), (ok, "PASS".to_string())]);
        }
    }
    v
}

/// Deletes every demo record (see the module comment for how they are recognised).
pub async fn remove(state: &AppState) -> Result<i64> {
    let like = format!("%{DOMAIN}");
    let mut tx = state.db.begin().await?;
    let customers: Vec<Uuid> = sqlx::query_scalar("SELECT c.id FROM customers c JOIN users u ON u.id = c.user_id WHERE u.email LIKE $1").bind(&like).fetch_all(&mut *tx).await?;
    let prospects: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM prospects WHERE email LIKE $1").bind(&like).fetch_all(&mut *tx).await?;
    let vendors: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM vendors WHERE email LIKE $1").bind(&like).fetch_all(&mut *tx).await?;
    let files: Vec<String> = sqlx::query_scalar("SELECT storage_path FROM legal_documents WHERE customer_id = ANY($1)").bind(&customers).fetch_all(&mut *tx).await?;
    for q in [
        "DELETE FROM purchase_orders WHERE vendor_id = ANY($3)",
        "DELETE FROM vendors WHERE id = ANY($3)",
        "DELETE FROM work_orders WHERE customer_id = ANY($1)",
        "DELETE FROM tickets WHERE customer_id = ANY($1)",
        "DELETE FROM sales_followups WHERE customer_id = ANY($1)",
        "DELETE FROM noc_tasks WHERE customer_id = ANY($1)",
        "DELETE FROM payment_promises WHERE customer_id = ANY($1)",
        "DELETE FROM customer_prices WHERE customer_id = ANY($1)",
        "DELETE FROM service_inquiries WHERE customer_id = ANY($1)",
        "DELETE FROM billing_attachments WHERE customer_id = ANY($1)",
        "UPDATE user_services SET pending_doc_id = NULL, quotation_id = NULL WHERE customer_id = ANY($1)",
        "UPDATE billing_documents SET source_doc_id = NULL, change_service_id = NULL WHERE customer_id = ANY($1) OR prospect_id = ANY($2)",
        "UPDATE service_docs SET parent_id = NULL WHERE customer_id = ANY($1)",
        "DELETE FROM service_docs WHERE customer_id = ANY($1)",
        "DELETE FROM pre_orders WHERE customer_id = ANY($1)",
        "UPDATE prospects SET invitation_id = NULL WHERE id = ANY($2)",
        "DELETE FROM client_invitations WHERE prospect_id = ANY($2)",
        // Catatan di luar data demo yang menunjuk penawaran demo dilepas tautannya.
        "UPDATE purchase_orders SET quotation_id = NULL WHERE quotation_id IN (SELECT id FROM billing_documents WHERE customer_id = ANY($1) OR prospect_id = ANY($2))",
        "UPDATE pre_orders SET quotation_id = NULL WHERE quotation_id IN (SELECT id FROM billing_documents WHERE customer_id = ANY($1) OR prospect_id = ANY($2))",
        "UPDATE service_inquiries SET quotation_id = NULL WHERE quotation_id IN (SELECT id FROM billing_documents WHERE customer_id = ANY($1) OR prospect_id = ANY($2))",
        "DELETE FROM billing_documents WHERE customer_id = ANY($1) OR prospect_id = ANY($2)",
        "DELETE FROM coverage_checks WHERE customer_id = ANY($1) OR prospect_id = ANY($2)",
        "DELETE FROM prospects WHERE id = ANY($2) OR customer_id = ANY($1)",
        "DELETE FROM user_services WHERE customer_id = ANY($1)",
        "DELETE FROM customers WHERE id = ANY($1)",
    ] {
        sqlx::query(q).bind(&customers).bind(&prospects).bind(&vendors).execute(&mut *tx).await?;
    }
    sqlx::query("DELETE FROM network_monitors WHERE name LIKE 'DEMO %' AND kuma_monitor_id IS NULL").execute(&mut *tx).await?;
    // Produk demo yang dipakai pelanggan di luar data demo tidak bisa dihapus: dinonaktifkan saja.
    sqlx::query(
        "DELETE FROM products WHERE code LIKE 'DMO-%' AND NOT EXISTS (SELECT 1 FROM user_services s WHERE s.product_id = products.id)
           AND NOT EXISTS (SELECT 1 FROM pre_orders o WHERE o.product_id = products.id)",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE products SET is_active = false, is_public = false WHERE code LIKE 'DMO-%'").execute(&mut *tx).await?;
    sqlx::query("DELETE FROM product_categories WHERE name LIKE 'DEMO %' AND NOT EXISTS (SELECT 1 FROM products p WHERE p.category_id = product_categories.id)").execute(&mut *tx).await?;
    // Demo staff: anything they created or approved on real records keeps working (their ids stay referenced) — disable instead.
    let users: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE email LIKE $1").bind(&like).fetch_all(&mut *tx).await?;
    for u in users {
        sqlx::query("SAVEPOINT demo_user").execute(&mut *tx).await?;
        let gone = sqlx::query("DELETE FROM users WHERE id = $1").bind(u).execute(&mut *tx).await.is_ok();
        if gone {
            sqlx::query("RELEASE SAVEPOINT demo_user").execute(&mut *tx).await?;
        } else {
            sqlx::query("ROLLBACK TO SAVEPOINT demo_user").execute(&mut *tx).await?;
            sqlx::query("UPDATE users SET disabled_at = now(), email = 'removed-' || id::text || '@demo.invalid' WHERE id = $1").bind(u).execute(&mut *tx).await?;
        }
    }
    crate::util::audit(&mut *tx, None, Some("cli"), "demo.removed", "system", None, Some(json!({ "customers": customers.len() }))).await?;
    tx.commit().await?;
    state.storage.remove_all(&files).await;
    Ok(customers.len() as i64)
}

/// A one-page PDF reading "CONTOH DOKUMEN — DATA DEMO" (used for the demo verification documents).
fn demo_pdf() -> Vec<u8> {
    use printpdf::{BuiltinFont, Mm, PdfDocument};
    let (doc, page, layer) = PdfDocument::new("Contoh", Mm(210.0), Mm(297.0), "page");
    let font = doc.add_builtin_font(BuiltinFont::HelveticaBold).expect("font");
    let l = doc.get_page(page).get_layer(layer);
    l.use_text("CONTOH DOKUMEN - DATA DEMO", 22.0, Mm(30.0), Mm(160.0), &font);
    l.use_text("Bukan dokumen asli.", 14.0, Mm(30.0), Mm(148.0), &font);
    doc.save_to_bytes().expect("pdf")
}
