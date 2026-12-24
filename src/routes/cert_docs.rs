//! Isi cetakan Berita Acara Aktivasi (SAC) dan Berita Acara Serah Terima (SHC): blok bernomor di atas `render_form`.
//! SAC: data & detail teknis (titik A/B atau rack), lalu pelaksanaan, hasil tes, foto, tanda tangan.
//! SHC: hasil & serah terima + tanda tangan, lalu lampiran kontak gangguan dan eskalasi.

use super::billing_pdf::{bi, FormDoc, FormTable, Signer, SofBlock};
use crate::error::AppResult;
use crate::i18n;
use crate::render::BRAND_LEGAL;
use crate::signature::SigImage;
use crate::state::AppState;
use chrono::{Datelike, NaiveDate};

/// Baris tabel titik A / titik B (Network): (kunci, label). Kunci form: `a_<kunci>` dan `b_<kunci>`.
pub const POINT_KEYS: [(&str, &str); 10] = [
    ("address", "Address"), ("coords", "Coordinates"), ("room", "Building / room"), ("device", "Device"), ("sn", "SN"),
    ("port", "Port / interface"), ("connector", "Media / connector"), ("odp", "ODP / core"), ("ip", "IP address"), ("pic", "Site contact"),
];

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
    ("test_latency", "Latency to IIX", "<= 10 ms", false),
    ("test_loss", "Packet loss", "<= 0,5%", false),
    ("test_power", "Power A and B", "On", true),
    ("test_link", "Uplink", "Up", true),
    ("test_temp", "Rack temperature", "18-27 C", true),
    ("test_ping", "Ping to IIX", "<= 10 ms", true),
];

/// Kunci tambahan yang boleh disimpan dari form SAC (nilai tes lama ditangani terpisah).
pub fn extra_keys() -> Vec<String> {
    let mut out: Vec<String> = vec!["cable_length".into(), "rack_devices".into(), "work_note".into()];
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
         WHERE w.ba_id = $1 AND w.status <> 'CANCELLED' AND f.kind = 'PHOTO' ORDER BY f.created_at LIMIT 4",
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
    let (sof_no, sof) = data(root, "BA").await?.unwrap_or_else(empty);
    let (sac_no, sac_data) = data(root, "BAA").await?.unwrap_or_else(empty);
    let (msa_no, msa) = data(root, "PKS").await?.unwrap_or_else(empty);
    // Data teknis selalu dari SAC (SHC memakai isian SAC).
    let tech = |k: &str| if sac { doc.field(k) } else { text(&sac_data.0, k) };
    let svc: Option<(String, String)> = sqlx::query_as("SELECT service_name, service_code FROM user_services WHERE quotation_id = $1 ORDER BY created_at LIMIT 1")
        .bind(doc.quotation_id)
        .fetch_optional(&state.db)
        .await?;
    let (svc_name, svc_code) = svc.unwrap_or_else(|| (items.iter().find(|i| i.line_kind == "MRC").map(|i| i.description.clone()).unwrap_or_default(), String::new()));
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
    let line_name = match doc.service_line.as_deref() {
        Some("CLOUD") => "Wise Cloud",
        Some("MANAGED") => "Wise Managed",
        _ => "Wise Network",
    };
    let pic = [text(&sof.0, "site_pic"), text(&sof.0, "site_phone")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    let location = if cloud { "Data Center Wise Cloud".to_string() } else { text(&sof.0, "install_address").replace('\n', ", ") };

    let mut s = Sections { n: 0, blocks: Vec::new() };
    if !sac && !goods {
        let trial = !sac_data.0.get("trial_until").and_then(|x| x.as_str()).unwrap_or_default().is_empty();
        let title = if trial && !cloud { t("TRIAL PASSED") } else { t("WORKING PROPERLY") };
        s.blocks.push(SofBlock::Verdict(title, t("The service works properly as it should.")));
    }
    s.kv("Parties", vec![
        (t("Provider"), BRAND_LEGAL.to_string()),
        (t("Customer"), doc.customer_name.clone()),
        (t("Address"), address.clone().unwrap_or_default().replace('\n', ", ")),
        ("NPWP".into(), npwp.unwrap_or_default().to_string()),
        (t("Site contact"), pic),
    ]);
    let refs = vec![
        (t("Quotation"), quote_no.clone()),
        (t("Subscription form"), sof_no),
        (t("Work order"), wo_numbers),
        (t("Activation certificate"), if sac { String::new() } else { sac_no }),
        ("MSA".into(), if sac { String::new() } else { msa_no }),
    ];
    s.kv("References", refs);
    s.kv("Service data", vec![
        (t("Service line"), line_name.to_string()),
        (t("Service"), svc_name),
        (t("Service code"), svc_code.clone()),
        (t("Location"), location),
        (t("Coordinates"), if cloud { String::new() } else { text(&sof.0, "site_coords") }),
    ]);

    let act = tech("activation_date");
    let until = tech("trial_until");
    let trial_days: i64 = tech("trial_days").parse().unwrap_or(0);

    if sac {
        s.kv("Activation", vec![
            (t("Activation date"), day(&act).unwrap_or_default()),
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

    let mut technicians = String::new();
    if sac {
        s.blocks.push(SofBlock::PageBreak);
        let offset = chrono::FixedOffset::east_opt(state.cfg.tz_offset_hours * 3600).or_else(|| chrono::FixedOffset::east_opt(7 * 3600)).expect("offset");
        let clock = |d: Option<chrono::DateTime<chrono::Utc>>| d.map(|d| d.with_timezone(&offset).format("%d/%m/%Y %H:%M WIB").to_string()).unwrap_or_default();
        technicians = wos.iter().filter_map(|w| w.4.clone()).collect::<Vec<_>>().join(", ");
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
            s.bar("Photo evidence");
            s.blocks.push(SofBlock::Photos(shots));
        }
        let statement = if trial_days > 0 {
            format!("{} {trial_days} {}", t("The service above has been installed, tested and is active. A trial of"), t("days runs from the activation date."))
        } else if cloud {
            t("The service above has been installed, tested and is active. Monthly billing starts from the activation date.")
        } else {
            t("The service above has been installed, tested and is active. Monthly billing starts once the partnership work order is signed.")
        };
        s.note("Statement", statement);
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
        let months = text(&msa.0, "contract_months");
        s.kv("Handover", vec![
            (t("Activation date"), day(&act).unwrap_or_default()),
            (t("Handover date"), day(&hd).unwrap_or_default()),
            (t("Monthly billing starts"), if goods { String::new() } else { day(&hd).unwrap_or_default() }),
            (t("Contract length"), if months.is_empty() { String::new() } else { format!("{months} {}", t("months")) }),
            (t("Service level (SLA)"), if goods { String::new() } else { "99,5%".into() }),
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
        let mut statement = t("The provider hands over and the customer accepts the above in good and complete condition, working as it should.");
        if goods {
            statement = format!("{statement} {}", t("Ownership of the goods passes to the customer once all invoices for the goods and work are paid. Warranty follows the principal's terms."));
        }
        s.note("Statement", statement);
    }
    if !doc.field("notes").is_empty() {
        s.note("Notes", doc.field("notes"));
    }

    if sac {
        // Teknisi | Pihak Pertama | Pihak Kedua.
        out.signers.insert(0, Signer { caption: t("Technician"), org: BRAND_LEGAL.to_string(), name: technicians.split(", ").next().unwrap_or_default().to_string(), role: String::new(), stamp: false, note: None, image: None });
    }
    s.blocks.push(SofBlock::Signatures);

    if !sac {
        let c = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
        let or = |a: &str, b: String| if a.is_empty() { b } else { a.to_string() };
        s.blocks.push(SofBlock::PageBreak);
        s.n = 0;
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
    }

    out.to = None;
    out.facts = Vec::new();
    out.intro = None;
    out.sections = Vec::new();
    out.tables = Vec::new();
    out.terms = Vec::new();
    out.closing = None;
    out.blocks = s.blocks;
    out.subtitle = Some(if sac { "Service activation certificate" } else { "Service handover certificate" }.into());
    Ok(())
}
