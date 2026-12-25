//! Isi cetakan Berita Acara Aktivasi (SAC) dan Berita Acara Serah Terima (SHC): blok bernomor di atas `render_form`.
//! SAC: data & detail teknis (titik A/B atau rack), lalu pelaksanaan, hasil tes, foto, tanda tangan.
//! SHC: hasil & serah terima + tanda tangan, lalu lampiran kontak gangguan dan eskalasi.

use super::billing_pdf::{bi, FormDoc, FormTable, SofBlock};
use crate::error::AppResult;
use crate::i18n;
use crate::signature::SigImage;
use crate::state::AppState;
use chrono::{Datelike, NaiveDate};

/// Baris tabel titik A / titik B (Network): (kunci, label). Kunci form: `a_<kunci>` dan `b_<kunci>`.
pub const POINT_KEYS: [(&str, &str); 10] = [
    ("address", "Address"), ("coords", "Coordinates"), ("room", "Building / room"), ("device", "Device"), ("sn", "SN"),
    ("port", "Port / interface"), ("connector", "Media / connector"), ("odp", "ODP / core"), ("ip", "IP address"), ("pic", "Site contact"),
];

/// Kunci tambahan isian SHC.
pub const SHC_KEYS: [&str; 6] = ["customer_po", "ticket_no", "capacity_ok", "device_ok", "cable_ok", "facilities"];

/// Rack (Cloud).
pub const RACK_KEYS: [(&str, &str); 9] = [
    ("rack_dc", "Data center"), ("rack_room", "Room / row"), ("rack_no", "Rack number"), ("rack_u", "U position"), ("rack_side", "Rack side"),
    ("power_port", "Power (PDU port)"), ("power_capacity", "Power capacity"), ("uplink", "Uplink"), ("access_list", "Registered access"),
];

/// Hasil tes: (kunci, label, standar bawaan, khusus Cloud).
pub const TESTS: [(&str, &str, &str, bool); 9] = [
    ("test_optic", "Optical attenuation", ">= -25 dBm", false),
    ("test_down", "Download speed", ">= 95%", false),
    ("test_up", "Upload speed", ">= 95%", false),
    ("test_latency", "Latency to CPE", "<= 10 ms", false),
    ("test_loss", "Packet loss", "<= 0,5%", false),
    ("test_power", "Power A and B", "On", true),
    ("test_link", "Uplink", "Up", true),
    ("test_temp", "Rack temperature", "18-27 C", true),
    ("test_ping", "Ping to IIX", "<= 10 ms", true),
];

/// Kunci tambahan yang boleh disimpan dari form SAC (nilai tes lama ditangani terpisah).
pub fn extra_keys() -> Vec<String> {
    let mut out: Vec<String> = vec!["cable_length".into(), "rack_devices".into(), "work_note".into()];
    out.extend(["work_type", "media", "interface", "capacity", "route", "customer_po", "loaned_devices", "cpe_signal"].map(String::from));
    for (k, _) in POINT_KEYS {
        out.push(format!("a_{k}"));
        out.push(format!("b_{k}"));
    }
    out.extend(RACK_KEYS.iter().map(|(k, _)| k.to_string()));
    for (k, _, _, cloud) in TESTS {
        if cloud {
            out.push(k.to_string());
        }
        out.push(format!("{k}_std"));
        out.push(format!("{k}_ok"));
    }
    out
}

fn t(s: &str) -> String {
    bi(&i18n::tr_in("id", s), s)
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn day(d: &str) -> Option<String> {
    let d = NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
    let en = MONTHS[d.month0() as usize];
    Some(bi(&format!("{:02} {} {}", d.day(), i18n::tr_in("id", en), d.year()), &format!("{:02} {} {}", d.day(), en, d.year())))
}

/// Baris yang kosong tidak dicetak.
fn filled(rows: Vec<(String, String)>) -> Vec<(String, String)> {
    rows.into_iter().filter(|(_, v)| !v.trim().is_empty()).collect()
}

/// Kotak 4 sel di atas semua dokumen layanan.
pub fn summary(customer_id: &str, line: &str, third: (String, String), manager: String) -> Option<(Vec<(String, String)>, (String, String))> {
    let dash = |v: String| if v.trim().is_empty() { "—".to_string() } else { v };
    Some((
        vec![(t("Customer ID"), dash(customer_id.to_string())), (t("Service line"), line.to_string()), (third.0, dash(third.1)), (t("Account manager"), dash(manager))],
        (String::new(), String::new()),
    ))
}

/// Manajer akun = pembuat penawaran.
pub async fn account_manager(state: &AppState, quotation_id: Option<uuid::Uuid>) -> AppResult<String> {
    let Some(q) = quotation_id else { return Ok(String::new()) };
    Ok(sqlx::query_scalar("SELECT NULLIF(u.full_name, '') FROM billing_documents d JOIN users u ON u.id = d.created_by WHERE d.id = $1")
        .bind(q)
        .fetch_optional(&state.db)
        .await?
        .flatten()
        .unwrap_or_default())
}

/// Satu pihak di tabel "Para pihak".
#[derive(Default)]
pub struct Party {
    pub name: String,
    pub role: String,
    pub company: String,
    pub address: String,
    pub npwp: String,
    pub contact: String,
}

pub fn parties(mut ours: Party, theirs: Party) -> FormTable {
    // Pelanggan perorangan (tanpa perusahaan): kami diwakili Direktur atas nama pribadi, tanpa nama PT.
    if theirs.company.is_empty() && !ours.company.is_empty() {
        ours.name = std::mem::take(&mut ours.company);
        ours.role = t("Director");
    }
    let rows = [
        (t("Name"), ours.name, theirs.name),
        (t("Position"), ours.role, theirs.role),
        (t("Company"), ours.company, theirs.company),
        (t("Address"), ours.address, theirs.address),
        ("NPWP".into(), ours.npwp, theirs.npwp),
        (t("Site contact"), ours.contact, theirs.contact),
    ]
    .into_iter()
    .filter(|(_, a, b)| !a.is_empty() || !b.is_empty())
    .map(|(k, a, b)| vec![k, a, b])
    .collect();
    FormTable { title: None, cols: vec![(String::new(), 33.0, false), (t("Provider"), 70.0, false), (t("Customer"), 70.0, false)], rows }
}

/// Alamat kantor pusat dari Pengaturan.
pub fn head_office(c: &crate::settings::CompanySettings) -> String {
    c.offices.iter().find(|o| o.label.to_lowercase().contains("head")).or(c.offices.first()).map(|o| o.address.replace('\n', ", ")).unwrap_or_default()
}

struct Sections {
    n: usize,
    blocks: Vec<SofBlock>,
}

impl Sections {
    fn bar(&mut self, title: &str) {
        self.n += 1;
        self.blocks.push(SofBlock::Bar(format!("{}. {}", self.n, t(title)), None));
    }
    fn kv(&mut self, title: &str, rows: Vec<(String, String)>) {
        let rows = filled(rows);
        if !rows.is_empty() {
            self.bar(title);
            self.blocks.push(SofBlock::Kv(rows));
        }
    }
    fn table(&mut self, cols: &[(&str, f32)], rows: Vec<Vec<String>>) {
        self.blocks.push(SofBlock::Table(FormTable { title: None, cols: cols.iter().map(|(c, w)| (if c.is_empty() { String::new() } else { t(c) }, *w, false)).collect(), rows }));
    }
    fn note(&mut self, title: &str, text: String) {
        self.bar(title);
        self.blocks.push(SofBlock::Note(text, false));
    }
}

/// Foto bukti dari SPK: diperkecil agar PDF tetap ringan; yang tidak terbaca dilewati.
async fn photos(state: &AppState, root: uuid::Uuid) -> AppResult<Vec<(String, SigImage)>> {
    let files: Vec<(String, String)> = sqlx::query_as(
        "SELECT f.path, f.original_name FROM work_order_files f JOIN work_orders w ON w.id = f.work_order_id
         WHERE w.ba_id = $1 AND w.status <> 'CANCELLED' AND f.kind = 'PHOTO' ORDER BY f.created_at LIMIT 6",
    )
    .bind(root)
    .fetch_all(&state.db)
    .await?;
    let mut out = Vec::new();
    for (path, name) in files {
        let Ok(bytes) = state.storage.read(&path).await else { continue };
        let img = tokio::task::spawn_blocking(move || {
            image::load_from_memory(&bytes).ok().map(|i| {
                let i = i.thumbnail(700, 700).to_rgb8();
                SigImage { width: i.width() as usize, height: i.height() as usize, rgb: i.into_raw() }
            })
        })
        .await
        .map_err(|e| anyhow::anyhow!(e))?;
        if let Some(img) = img {
            out.push((name, img));
        }
    }
    Ok(out)
}

pub async fn build(
    state: &AppState,
    doc: &super::docs::ServiceDoc,
    items: &[super::shared::BillingItem],
    address: &Option<String>,
    npwp: Option<&str>,
    out: &mut FormDoc,
) -> AppResult<()> {
    let sac = doc.doc_kind == "BAA";
    let cloud = doc.service_line.as_deref() == Some("CLOUD");
    let goods = doc.service_line.as_deref() == Some("MANAGED");
    let root = doc.parent_id.unwrap_or(doc.id);
    let data = |id: uuid::Uuid, kind: &'static str| {
        sqlx::query_as::<_, (String, sqlx::types::Json<serde_json::Value>)>(
            "SELECT COALESCE(doc_number, ''), data FROM service_docs WHERE (id = $1 OR parent_id = $1) AND doc_kind = $2 ORDER BY created_at DESC LIMIT 1",
        )
        .bind(id)
        .bind(kind)
        .fetch_optional(&state.db)
    };
    let text = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string();
    let empty = || (String::new(), sqlx::types::Json(serde_json::Value::Null));
    // Alur baru: akarnya Formulir Berlangganan (FAB); data lama (BA) hanya dipakai untuk isian lokasi.
    let (sof_no, sof) = match data(root, "FAB").await? {
        Some(f) => f,
        None => (String::new(), data(root, "BA").await?.unwrap_or_else(empty).1),
    };
    let (sac_no, sac_data) = data(root, "BAA").await?.unwrap_or_else(empty);
    let (msa_no, msa) = data(root, "PKS").await?.unwrap_or_else(empty);
    // Data teknis selalu dari SAC (SHC memakai isian SAC).
    let tech = |k: &str| if sac { doc.field(k) } else { text(&sac_data.0, k) };
    let svc: Option<(String, String)> = sqlx::query_as("SELECT service_name, service_code FROM user_services WHERE quotation_id = $1 ORDER BY created_at LIMIT 1")
        .bind(doc.quotation_id)
        .fetch_optional(&state.db)
        .await?;
    let (svc_name, svc_code) = svc.unwrap_or_else(|| (items.iter().find(|i| i.line_kind == "MRC").or(items.first()).map(|i| i.description.clone()).unwrap_or_default(), String::new()));
    let wos: Vec<(String, Option<chrono::DateTime<chrono::Utc>>, Option<chrono::DateTime<chrono::Utc>>, Vec<String>, Option<String>)> = sqlx::query_as(
        "SELECT COALESCE(w.wo_number, ''), COALESCE(w.arrived_at, w.started_at), w.completed_at, w.checklist,
                (SELECT string_agg(u.full_name, ', ' ORDER BY u.full_name) FROM work_order_assignees a JOIN users u ON u.id = a.user_id WHERE a.work_order_id = w.id)
         FROM work_orders w WHERE w.ba_id = $1 AND w.status <> 'CANCELLED' ORDER BY w.created_at",
    )
    .bind(root)
    .fetch_all(&state.db)
    .await?;
    let wo_numbers = wos.iter().map(|w| w.0.clone()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" · ");
    let quote_no = doc.quotation_number.clone().unwrap_or_default();
    let sku: Option<String> = match items.iter().find(|i| i.line_kind == "MRC").or(items.first()) {
        Some(i) => sqlx::query_scalar("SELECT code FROM products WHERE lower(name) = lower($1) ORDER BY is_active DESC LIMIT 1").bind(&i.description).fetch_optional(&state.db).await?.flatten(),
        None => None,
    };
    let product_id = [sku.unwrap_or_default(), svc_code.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    let customer_code: String = sqlx::query_scalar("SELECT customer_code FROM customers WHERE id = $1").bind(doc.customer_id).fetch_optional(&state.db).await?.unwrap_or_default();
    let line_name = match doc.service_line.as_deref() {
        Some("CLOUD") => "Wise Cloud",
        Some("MANAGED") => "Wise Managed",
        _ => "Wise Network",
    };
    let pic = [text(&sof.0, "site_pic"), text(&sof.0, "site_phone")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    let location = if cloud { "Data Center Wise Cloud".to_string() } else { text(&sof.0, "install_address").replace('\n', ", ") };

    let c = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
    let mut s = Sections { n: 0, blocks: Vec::new() };
    // Kalimat pembuka: hari dan tanggal aktivasi (SAC) atau serah terima (SHC).
    let when = if sac { doc.field("activation_date") } else { doc.field("handover_date") };
    if let Ok(d) = NaiveDate::parse_from_str(&when, "%Y-%m-%d") {
        const DAYS: [(&str, &str); 7] = [("Senin", "Monday"), ("Selasa", "Tuesday"), ("Rabu", "Wednesday"), ("Kamis", "Thursday"), ("Jumat", "Friday"), ("Sabtu", "Saturday"), ("Minggu", "Sunday")];
        let (id, en) = DAYS[d.weekday().num_days_from_monday() as usize];
        let (m_en, m_id) = (MONTHS[d.month0() as usize], i18n::tr_in("id", MONTHS[d.month0() as usize]));
        s.blocks.push(SofBlock::Note(bi(
            &format!("Pada hari ini {id}, tanggal {} {m_id} {}, kami yang bertanda tangan di bawah ini:", d.day(), d.year()),
            &format!("On this {en}, {} {m_en} {}, we the undersigned:", d.day(), d.year()),
        ), false));
    }
    // Para pihak: nama dan jabatan sama dengan blok tanda tangan; data kami dari Pengaturan.
    // Perorangan: tanpa nama PT, penjualnya Direktur.
    let ent = npwp.is_some();
    let who = |i: usize| out.signers.get(i).map(|x| (x.name.clone(), x.role.clone())).unwrap_or_default();
    let ((our_name, our_role), (their_name, their_role)) = (who(0), who(1));
    let table = parties(
        Party { name: our_name, role: our_role, company: if ent { c.legal_name() } else { c.seller_name(false) }, address: head_office(&c), npwp: if ent { c.npwp.clone() } else { String::new() }, contact: String::new() },
        Party { name: their_name, role: their_role, company: if ent { doc.customer_name.clone() } else { String::new() }, address: address.clone().unwrap_or_default().replace('\n', ", "), npwp: npwp.unwrap_or_default().to_string(), contact: pic },
    );
    s.bar("Parties");
    s.blocks.push(SofBlock::Table(table));
    let refs = vec![
        (t("Quotation"), quote_no.clone()),
        (t("Subscription form"), sof_no),
        (t("Work order"), wo_numbers),
        (t("Activation certificate"), if sac { String::new() } else { sac_no }),
        (t("Customer PO number"), doc.field("customer_po")),
        (t("Product ID"), product_id),
        (t("Ticket number"), doc.field("ticket_no")),
        ("MSA".into(), if sac { String::new() } else { msa_no }),
    ];
    s.kv("References", refs);
    s.kv("Service data", vec![
        (t("Service line"), line_name.to_string()),
        (t("Service"), svc_name),
        (t("Service code"), svc_code.clone()),
        (t("Type of work"), tech("work_type")),
        (t("Media"), tech("media")),
        (t("Interface"), tech("interface")),
        (t("Capacity"), tech("capacity")),
        (t("Route"), tech("route")),
        (t("Location"), location),
        (t("Coordinates"), if cloud { String::new() } else { text(&sof.0, "site_coords") }),
    ]);

    let act = tech("activation_date");
    let until = tech("trial_until");
    let trial_days: i64 = tech("trial_days").parse().unwrap_or(0);

    let term: i64 = [text(&msa.0, "contract_months"), text(&sof.0, "contract_months")].iter().find_map(|v| v.parse().ok()).unwrap_or(12);
    let period = match NaiveDate::parse_from_str(&act, "%Y-%m-%d").ok().filter(|_| !goods) {
        Some(a) => {
            let end = a + chrono::Months::new(term.max(1) as u32) - chrono::Duration::days(1);
            format!("{} - {} ({term} {})", day(&act).unwrap_or_default(), day(&end.format("%Y-%m-%d").to_string()).unwrap_or_default(), t("months"))
        }
        None => String::new(),
    };
    if sac {
        s.kv("Activation", vec![
            (t("Activation date"), day(&act).unwrap_or_default()),
            (t("Service period"), period),
            (t("Trial period"), match (day(&act), day(&until)) { (Some(a), Some(b)) if trial_days > 0 => format!("{a} - {b}"), _ => String::new() }),
        ]);
    }

    // Detail teknis: titik A/B (Network) atau rack (Cloud), lalu sirkuit dan perangkat.
    let points: Vec<Vec<String>> = POINT_KEYS
        .iter()
        .filter_map(|(k, label)| {
            let (a, b) = (tech(&format!("a_{k}")), tech(&format!("b_{k}")));
            (!a.is_empty() || !b.is_empty()).then(|| vec![t(label), a, b])
        })
        .collect();
    let circuit = vec![
        (t("Bandwidth"), tech("bandwidth")),
        (t("Public IP"), tech("public_ip")),
        ("VLAN".into(), tech("vlan")),
        (t("Cable length"), tech("cable_length")),
        (t("Device SN"), tech("device_sn")),
        (t("Device IP"), tech("device_ip")),
        (t("Signal at customer device"), tech("cpe_signal")),
        (t("Our Peering ASN"), if doc.service_line.as_deref() == Some("NETWORK") && items.iter().any(|i| i.description.to_lowercase().contains("transit")) { c.peering_asn.clone() } else { String::new() }),
        (t("Service details"), tech("service_detail").replace('\n', "; ")),
    ];
    let rack: Vec<(String, String)> = filled(RACK_KEYS.iter().map(|(k, label)| (t(label), tech(k))).collect());
    let hosted: Vec<Vec<String>> = tech("rack_devices")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut p = l.split('|').map(|x| x.trim().to_string());
            vec![p.next().unwrap_or_default(), p.next().unwrap_or_default(), p.next().unwrap_or_default()]
        })
        .collect();
    if !points.is_empty() || !rack.is_empty() || !hosted.is_empty() || !filled(circuit.clone()).is_empty() {
        s.bar("Technical details");
        if cloud {
            if !rack.is_empty() {
                s.blocks.push(SofBlock::Kv(rack));
            }
            if !hosted.is_empty() {
                s.table(&[("Device", 93.0), ("U position", 30.0), ("SN", 50.0)], hosted);
            }
        } else if !points.is_empty() {
            s.table(&[("Parameter", 37.0), ("Point A", 68.0), ("Point B", 68.0)], points);
        }
        let circuit = filled(circuit);
        if !circuit.is_empty() {
            s.blocks.push(SofBlock::Kv(circuit));
        }
    }

    let loaned: Vec<Vec<String>> = if sac {
        tech("loaned_devices")
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| {
                let mut p: Vec<String> = l.split('|').map(|x| x.trim().to_string()).collect();
                p.resize(4, String::new());
                p
            })
            .collect()
    } else {
        Vec::new()
    };
    if !loaned.is_empty() {
        s.bar("Loaned devices");
        s.table(&[("Device", 75.0), ("SN", 45.0), ("Qty", 18.0), ("Location", 35.0)], loaned);
    }

    if sac {
        let offset = chrono::FixedOffset::east_opt(state.cfg.tz_offset_hours * 3600).or_else(|| chrono::FixedOffset::east_opt(7 * 3600)).expect("offset");
        let clock = |d: Option<chrono::DateTime<chrono::Utc>>| d.map(|d| d.with_timezone(&offset).format("%d/%m/%Y %H:%M WIB").to_string()).unwrap_or_default();
        let technicians = wos.iter().filter_map(|w| w.4.clone()).collect::<Vec<_>>().join(", ");
        let checklist: Vec<String> = wos.iter().flat_map(|w| w.3.iter().cloned()).collect();
        s.kv("Work carried out", vec![
            (t("Technician"), technicians.clone()),
            (t("Start time"), clock(wos.iter().filter_map(|w| w.1).min())),
            (t("Finish time"), clock(wos.iter().filter_map(|w| w.2).max())),
            (t("Work checklist"), checklist.join("; ")),
        ]);
        let tests: Vec<Vec<String>> = TESTS
            .iter()
            .filter(|(k, _, _, c)| *c == cloud && !doc.field(k).is_empty())
            .map(|(k, label, std, _)| {
                let own = doc.field(&format!("{k}_std"));
                let status = match doc.field(&format!("{k}_ok")).as_str() {
                    "PASS" => t("Pass"),
                    "FAIL" => t("Fail"),
                    _ => String::new(),
                };
                vec![t(label), if own.is_empty() { std.to_string() } else { own }, doc.field(k), status]
            })
            .collect();
        if !tests.is_empty() {
            s.bar("Activation test results");
            s.table(&[("Test parameter", 63.0), ("Standard", 42.0), ("Result", 42.0), ("Status", 26.0)], tests);
        }
        let shots = photos(state, root).await?;
        if !shots.is_empty() {
            s.bar("Photos & traffic graph");
            s.blocks.push(SofBlock::Photos(shots));
        }
        let statement = if trial_days > 0 {
            format!("{} {trial_days} {}", t("The service above has been installed, tested and is active. A trial of"), t("days runs from the activation date."))
        } else if cloud {
            t("The service above has been installed, tested and is active. Monthly billing starts from the activation date.")
        } else {
            t("The service above has been installed, tested and is active. Monthly billing starts once the Internet Partnership work order is signed.")
        };
        let deemed = t("This certificate is deemed approved if it is not returned within 7 (seven) days.");
        s.note("Statement", format!("{statement} {deemed}"));
    } else {
        let hd = doc.field("handover_date");
        if trial_days > 0 {
            s.kv("Trial result", vec![
                (t("Trial period"), match (day(&act), day(&until)) { (Some(a), Some(b)) => format!("{a} - {b}"), _ => String::new() }),
                (t("Disruptions"), doc.field("trial_issue")),
                (t("Uptime"), doc.field("trial_uptime")),
                (t("Trial notes"), doc.field("trial_notes").replace('\n', "; ")),
            ]);
        }
        let verdict = |k: &str| match doc.field(k).as_str() {
            "PASS" => t("Feasible"),
            "FAIL" => t("Not feasible"),
            _ => String::new(),
        };
        if !cloud && !goods {
            s.kv("Feasibility check", vec![
                (t("Capacity meets the minimum"), verdict("capacity_ok")),
                (t("Devices (modem, SFP)"), verdict("device_ok")),
                (t("Cable / core"), verdict("cable_ok")),
            ]);
        }
        if cloud && !doc.field("facilities").is_empty() {
            s.note("Facilities handed over", doc.field("facilities").lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(", "));
        }
        s.kv("Handover", vec![
            (t("Activation date"), day(&act).unwrap_or_default()),
            (t("Handover date"), day(&hd).unwrap_or_default()),
            (t("Monthly billing starts"), if goods { String::new() } else { day(&hd).unwrap_or_default() }),
            (t("Contract length"), if goods || doc.service_line.as_deref() == Some("MANAGED") { String::new() } else { format!("{term} {}", t("months")) }),
            (t("Service level (SLA)"), {
                let transit = doc.service_line.as_deref() == Some("NETWORK") && items.iter().any(|i| i.description.to_lowercase().contains("transit"));
                super::docs::sla_for(doc.service_line.as_deref(), transit, &text(&sof.0, "sla")).map(|v| format!("{v}%")).unwrap_or_default()
            }),
        ]);
        let lines = |k: &str, cols: usize| -> Vec<Vec<String>> {
            doc.field(k)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(|l| {
                    let mut p: Vec<String> = l.split('|').map(|x| x.trim().to_string()).collect();
                    p.resize(cols, String::new());
                    p
                })
                .collect()
        };
        if goods {
            let rows = lines("serial_numbers", 4);
            if !rows.is_empty() {
                s.bar("Goods handed over");
                s.table(&[("Goods", 75.0), ("Qty", 18.0), ("SN", 40.0), ("Warranty", 40.0)], rows);
            }
            let work = lines("trial_notes", 2);
            if !work.is_empty() {
                s.bar("Work handed over");
                s.table(&[("Work", 99.0), ("Result", 74.0)], work);
            }
        } else if !doc.field("serial_numbers").is_empty() {
            s.kv("Devices handed over", vec![(t("Serial numbers & warranty"), doc.field("serial_numbers").replace('\n', "; "))]);
        }
        let or = |a: &str, b: String| if a.is_empty() { b } else { a.to_string() };
        s.kv("24-hour fault contacts", vec![
            (t("Phone / WhatsApp"), or(&c.noc_phone, c.phone.clone())),
            ("Email".into(), or(&c.noc_email, c.legal_email())),
            (t("Portal"), t("Help menu, create a ticket")),
        ]);
        let levels: Vec<Vec<String>> = c
            .escalation
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .enumerate()
            .map(|(i, l)| {
                let mut p = l.split('|').map(|x| x.trim().to_string());
                vec![(i + 1).to_string(), p.next().unwrap_or_default(), p.next().unwrap_or_default(), p.next().unwrap_or_default()]
            })
            .collect();
        if !levels.is_empty() {
            s.bar("Escalation levels");
            s.table(&[("Level", 18.0), ("Person in charge", 80.0), ("Mobile number", 45.0), ("Escalate after", 30.0)], levels);
        }
        s.bar("How to report");
        let code = if svc_code.is_empty() { String::new() } else { format!(" ({svc_code})") };
        s.blocks.push(SofBlock::Numbered(vec![
            format!("{}{code}.", t("State the service code")),
            t("Describe the fault and when it started."),
            t("Keep the ticket number for escalation."),
        ]));
        let mut statement = t("The provider hands over and the customer accepts the above in good and complete condition, working as it should.");
        if goods {
            statement = format!("{statement} {}", t("Ownership of the goods passes to the customer once all invoices for the goods and work are paid. Warranty follows the principal's terms."));
        }
        statement = format!("{statement} {}", t("This certificate is deemed approved if it is not returned within 7 (seven) days."));
        s.note("Statement", statement);
    }
    if !doc.field("notes").is_empty() {
        s.note("Notes", doc.field("notes"));
    }

    if !ent {
        for x in out.signers.iter_mut().take(1) {
            x.org = c.seller_name(false);
        }
    }
    if !sac && !goods {
        let trial = trial_days > 0 && !cloud;
        let period = match (day(&act), day(&until)) {
            (Some(a), Some(b)) if trial => format!(" {a} - {b}"),
            _ => String::new(),
        };
        let note = if trial {
            format!("{}{period} {}", t("The service has worked well, as it should, during the trial"), t("and is handed over."))
        } else {
            t("The service has worked well, as it should, and is handed over.")
        };
        s.blocks.push(SofBlock::Verdict(if trial { t("TRIAL PASSED") } else { t("WORKING PROPERLY") }, note));
    }
    let manager = account_manager(state, doc.quotation_id).await?;
    let date = if sac { day(&act) } else { day(&doc.field("handover_date")) }.unwrap_or_default();
    out.summary = summary(&customer_code, line_name, (if sac { t("Activation date") } else { t("Handover date") }, date), manager);
    s.blocks.push(SofBlock::Signatures);

    out.to = None;
    out.facts = Vec::new();
    out.intro = None;
    out.sections = Vec::new();
    out.tables = Vec::new();
    out.terms = Vec::new();
    out.closing = None;
    out.blocks = s.blocks;
    Ok(())
}
