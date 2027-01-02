//! Server-side PDF for billing documents: logo of the service line (Wise Cloud / Network / Managed, or the
//! company logo for merged documents), letterhead with the three offices, line kinds (MRC/OTC/Biaya Jasa/
//! Harga Perangkat), Coretax totals, payment block (berfaktur → company accounts, non-faktur tagihan → personal
//! accounts), PAID mark and a stamp box on paid enterprise receipts above Rp 5 juta.

use super::shared::{doc_items, doc_label, my_customer, BillingDoc, BillingItem, DOC_SELECT};
use crate::auth::CurrentUser;
use crate::calc;
use crate::error::{AppError, AppResult};
use crate::i18n;
use crate::render::format_idr;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use printpdf::path::PaintMode;
use printpdf::{
    BuiltinFont, Color, ColorBits, ColorSpace, Image, ImageFilter, ImageTransform, ImageXObject, IndirectFontRef, Line, Mm, PdfDocument,
    PdfLayerReference, Point, Px, Rect, Rgb,
};
use uuid::Uuid;

const LOGO_CLOUD: &[u8] = include_bytes!("../../assets/pdf/cloud.jpg");
const LOGO_NETWORK: &[u8] = include_bytes!("../../assets/pdf/network.jpg");
const LOGO_MANAGED: &[u8] = include_bytes!("../../assets/pdf/managed.jpg");
const LOGO_COMPANY: &[u8] = include_bytes!("../../assets/pdf/company.jpg");
const SWOOSH: &[u8] = include_bytes!("../../assets/pdf/swoosh.jpg");
const ICON_PHONE: &[u8] = include_bytes!("../../assets/pdf/icon-phone.jpg");
const ICON_MAIL: &[u8] = include_bytes!("../../assets/pdf/icon-mail.jpg");
const ICON_WEB: &[u8] = include_bytes!("../../assets/pdf/icon-web.jpg");

/// (jpeg bytes, width px, height px) for the logo of a service line; `None` = company logo.
pub fn logo_for(line: Option<&str>) -> (&'static [u8], usize, usize) {
    match line {
        Some("CLOUD") => (LOGO_CLOUD, 900, 274),
        Some("NETWORK") => (LOGO_NETWORK, 900, 274),
        Some("MANAGED") => (LOGO_MANAGED, 900, 274),
        _ => (LOGO_COMPANY, 1433, 452),
    }
}

pub use crate::settings::CompanySettings as Letterhead;

#[allow(dead_code)]
struct BillTo {
    /// Pelanggan perorangan: NIK, bukan NPWP.
    nik: Option<String>,
    npwp: Option<String>,
    address: Option<String>,
    phone: Option<String>,
    contact_name: Option<String>,
    contact_email: Option<String>,
    contact_phone: Option<String>,
}

pub async fn billing_pdf(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let doc: BillingDoc = sqlx::query_as(&format!("{DOC_SELECT} WHERE d.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    if user.is_staff && !user.can_doc(&doc.doc_type) {
        return Err(AppError::NotFound);
    }
    if !user.is_staff {
        let mine = my_customer(&state.db, user.id).await?.map(|c| Some(c.id) == doc.customer_id).unwrap_or(false);
        if !mine || !matches!(doc.status.as_str(), "APPROVED" | "SENT" | "PAID") {
            return Err(AppError::NotFound);
        }
    }
    let (bytes, name) = build_pdf(&state, doc, Some(&user.language)).await?;
    Ok(pdf_response(bytes, &name))
}

pub fn pdf_response(bytes: Vec<u8>, name: &str) -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (header::CONTENT_DISPOSITION, format!("inline; filename=\"{name}.pdf\"")),
            (header::CACHE_CONTROL, "private, no-store".to_string()),
        ],
        bytes,
    )
        .into_response()
}

/// Renders a document to PDF bytes (with its file name, without extension). The recipient block comes from the
/// customer, or - for a quotation to a prospect - from the prospect (name, phone, email only).
/// `viewer`: bahasa akun pengunduh. `None` (email, tautan publik) = bahasa akun pelanggan.
pub async fn build_pdf(state: &AppState, doc: BillingDoc, viewer: Option<&str>) -> AppResult<(Vec<u8>, String)> {
    let id = doc.id;
    let items = doc_items(&state.db, id).await?;
    let bill_to = match (doc.customer_id, doc.prospect_id) {
        (Some(cid), _) => {
            let (npwp, address, phone): (Option<String>, Option<String>, Option<String>) =
                sqlx::query_as("SELECT npwp_number, address, phone FROM customers WHERE id = $1").bind(cid).fetch_one(&state.db).await?;
            let contact: Option<(String, String, Option<String>)> =
                sqlx::query_as("SELECT name, email, phone FROM customer_contacts WHERE customer_id = $1 AND contact_type = 'BILLING'")
                    .bind(cid)
                    .fetch_optional(&state.db)
                    .await?;
            let nik: Option<String> = sqlx::query_scalar("SELECT NULLIF(ktp_number, '') FROM customers WHERE id = $1 AND customer_type = 'IND'").bind(cid).fetch_optional(&state.db).await?.flatten();
            BillTo {
                nik,
                npwp,
                address,
                phone,
                contact_name: contact.as_ref().map(|c| c.0.clone()),
                contact_email: contact.as_ref().map(|c| c.1.clone()),
                contact_phone: contact.and_then(|c| c.2),
            }
        }
        (None, Some(pid)) => {
            let (email, phone, pic): (String, String, String) = sqlx::query_as("SELECT email, phone, pic_name FROM prospects WHERE id = $1").bind(pid).fetch_one(&state.db).await?;
            BillTo { nik: None, npwp: None, address: None, phone: Some(phone), contact_name: Some(pic.clone()).filter(|p| !p.is_empty()), contact_email: Some(email), contact_phone: None }
        }
        (None, None) => return Err(AppError::NotFound),
    };
    // Unduhan mengikuti akun pengunduh; kiriman ke pelanggan mengikuti akunnya, penawaran ke prospek berbahasa Indonesia.
    let lang: String = match (viewer, doc.customer_id) {
        (Some(v), _) => v.to_string(),
        (None, Some(cid)) => sqlx::query_scalar("SELECT u.language FROM customers c JOIN users u ON u.id = c.user_id WHERE c.id = $1").bind(cid).fetch_one(&state.db).await?,
        (None, None) => "id".into(),
    };
    let head = Letterhead::load(&state.db, &state.cfg).await?;
    let name: String = doc_number_file(&doc);
    // S&K penawaran versi Indonesia: salinan di penawaran → template Pengaturan → isi bawaan.
    let sk = if doc.doc_type == "QUO" {
        let descs: Vec<&str> = items.iter().map(|i| i.description.as_str()).collect();
        let snapshot: Option<Vec<String>> = sqlx::query_scalar("SELECT terms_snapshot FROM billing_documents WHERE id = $1").bind(doc.id).fetch_one(&state.db).await?;
        Some(sk_points_for(&state.db, snapshot, &sk_key_for(&state.db, doc.service_line.as_deref(), &descs).await?, doc.customer_id.is_none()).await?)
    } else {
        None
    };
    let extra = bill_extra(state, &doc, &items, &lang).await?;
    let bytes = tokio::task::spawn_blocking(move || render(&doc, &items, &bill_to, &lang, &head, sk, &extra))
        .await
        .map_err(|e| anyhow::anyhow!(e))?
        .map_err(|e| anyhow::anyhow!("pdf: {e}"))?;
    Ok((bytes, name))
}

/// SKU / product description per line (catalogue product with the same name), service meta, signer, payment,
/// location, period and references for the printed quotation or invoice.
async fn bill_extra(state: &AppState, doc: &BillingDoc, items: &[BillingItem], lang: &str) -> AppResult<BillExtra> {
    use chrono::Datelike;
    let rows_db: Vec<(Option<String>, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT p.code, NULLIF(p.description, ''), s.service_code, s.service_line::text
         FROM billing_items i
         LEFT JOIN LATERAL (SELECT code, description FROM products WHERE lower(name) = lower(i.description) ORDER BY is_active DESC LIMIT 1) p ON true
         LEFT JOIN user_services s ON s.id = i.service_id
         WHERE i.document_id = $1 ORDER BY i.sort_order",
    )
    .bind(doc.id)
    .fetch_all(&state.db)
    .await?;
    let line_of = |l: Option<&str>| match l {
        Some("CLOUD") => "Wise Cloud",
        Some("NETWORK") => "Wise Network",
        Some("MANAGED") => "Wise Managed",
        _ => "",
    };
    let uoms: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT p.uom FROM billing_items i
         LEFT JOIN LATERAL (SELECT uom FROM products WHERE lower(name) = lower(i.description) ORDER BY is_active DESC LIMIT 1) p ON true
         WHERE i.document_id = $1 ORDER BY i.sort_order",
    )
    .bind(doc.id)
    .fetch_all(&state.db)
    .await?;
    let rows: Vec<(String, String, String)> = items
        .iter()
        .enumerate()
        .map(|(k, it)| {
            let r = rows_db.get(k).cloned().unwrap_or((None, None, None, None));
            let sku = r.0.unwrap_or_else(|| match it.line_kind.as_str() {
                "MRC" => "MRC".into(),
                "OTC" => "OTC".into(),
                "JASA" => "JASA".into(),
                "PERANGKAT" => "BRG".into(),
                _ => String::new(),
            });
            // Lini hanya ditulis per baris bila beda dari lini di kepala (faktur gabungan).
            let meta = match r.2 {
                Some(code) if r.3 == doc.service_line => code,
                Some(code) => format!("{}, {code}", line_of(r.3.as_deref())),
                None => String::new(),
            };
            (sku, r.1.unwrap_or_default(), meta)
        })
        .collect();
    // Signer: the sales person who made the quotation; Finance (approver) for invoices.
    let who = if doc.doc_type == "QUO" { "created_by" } else { "approved_by" };
    let signer_row: Option<(Option<String>, Option<String>)> =
        sqlx::query_as(&format!("SELECT NULLIF(u.full_name, ''), u.signature_path FROM billing_documents d JOIN users u ON u.id = d.{who} WHERE d.id = $1"))
            .bind(doc.id)
            .fetch_optional(&state.db)
            .await?;
    let signer = match signer_row {
        Some((Some(name), path)) => {
            let image = match path {
                Some(p) => match state.storage.read(&p).await {
                    Ok(bytes) => tokio::task::spawn_blocking(move || crate::signature::decode_png(&bytes).ok()).await.ok().flatten(),
                    Err(_) => None,
                },
                None => None,
            };
            Some((name, if doc.doc_type == "QUO" { "Sales".to_string() } else { "Finance".to_string() }, image))
        }
        _ => None,
    };
    let contact_name: Option<String> = match (doc.customer_id, doc.prospect_id) {
        (Some(c), _) => sqlx::query_scalar("SELECT name FROM customer_contacts WHERE customer_id = $1 AND contact_type = 'BILLING'").bind(c).fetch_optional(&state.db).await?,
        (None, Some(p)) => sqlx::query_scalar("SELECT NULLIF(pic_name, '') FROM prospects WHERE id = $1").bind(p).fetch_one(&state.db).await?,
        _ => None,
    };
    let mut extra = BillExtra { rows, uoms, signer, contact_name, ..Default::default() };
    if doc.doc_type == "QUO" {
        extra.target = inquiry_target(&state.db, doc.id).await?;
    }
    if doc.doc_type == "QUO" {
        if let Some(c) = doc.customer_id {
            extra.brand = sqlx::query_scalar("SELECT NULLIF(brand_name, '') FROM customers WHERE id = $1 AND customer_type::text <> 'ENT'").bind(c).fetch_optional(&state.db).await?.flatten();
        }
        extra.power_price = sqlx::query_scalar(
            "SELECT x.unit_price FROM billing_items i JOIN products p ON lower(p.name) = lower(i.description) JOIN products x ON x.id = p.excess_product_id
             WHERE i.document_id = $1 ORDER BY i.sort_order LIMIT 1",
        )
        .bind(doc.id)
        .fetch_optional(&state.db)
        .await?;
    }
    if doc.doc_type == "QUO" {
        let monthly = items.iter().any(|i| i.line_kind == "MRC");
        extra.payment = Some(i18n::tr_in(lang, if monthly { "Monthly" } else { "One-time payment" }));
        let descs: Vec<&str> = items.iter().map(|i| i.description.as_str()).collect();
        let key = sk_key_for(&state.db, doc.service_line.as_deref(), &descs).await?;
        extra.split = match doc.service_line.as_deref() {
            Some("CLOUD" | "MANAGED") => true,
            Some("NETWORK") => !is_kso_quote(&state.db, Some("NETWORK"), &descs).await?,
            _ => false,
        };
        extra.transit = key == "TRANSIT";
        let mrc_names: Vec<&str> = items.iter().filter(|i| i.line_kind == "MRC").map(|i| i.description.as_str()).collect();
        extra.fiber = !extra.transit && is_fiber(&state.db, &mrc_names).await?;
        extra.backhaul = extra.fiber && is_backhaul(&state.db, &mrc_names).await?;
        extra.points = crate::settings::points_text(&crate::settings::CompanySettings::load(&state.db, &state.cfg).await?.interconnect_points);
        if monthly && doc.service_line.as_deref() == Some("CLOUD") {
            let id = lang == "id";
            extra.payment = Some(
                match doc.bill_period.as_deref() {
                    Some("QUARTERLY") => if id { "Per 3 bulan, di muka" } else { "Every 3 months, in advance" },
                    Some(_) => if id { "Bulanan, di muka" } else { "Monthly, in advance" },
                    None => if id { "Bulanan atau per 3 bulan, dipilih saat menyetujui" } else { "Monthly or every 3 months, chosen on approval" },
                }
                .to_string(),
            );
        }
        let colo: Vec<(Option<i16>,)> = sqlx::query_as(
            "SELECT DISTINCT p.power_amp FROM billing_items i JOIN products p ON lower(p.name) = lower(i.description)
             WHERE i.document_id = $1 AND i.line_kind = 'MRC' AND (p.power_amp IS NOT NULL OR lower(p.name) LIKE '%colocation%') ORDER BY 1",
        )
        .bind(doc.id)
        .fetch_all(&state.db)
        .await?;
        if !colo.is_empty() {
            extra.colo = Some(colo.iter().filter_map(|c| c.0.map(|a| format!("{a} A"))).collect::<Vec<_>>().join(" / "));
        }
        let site: Option<String> = sqlx::query_scalar(
            "SELECT NULLIF(concat_ws(E'\n', NULLIF(data->>'install_address', ''), NULLIF(data->>'site_coords', '')), '') FROM service_docs WHERE quotation_id = $1 AND doc_kind = 'FAB' ORDER BY created_at LIMIT 1",
        )
        .bind(doc.id)
        .fetch_optional(&state.db)
        .await?
        .flatten();
        extra.location = match doc.service_line.as_deref() {
            Some("CLOUD") => None,
            // Network: alamat dan titik hasil cek coverage (wajib sebelum penawaran).
            Some("NETWORK") => sqlx::query_scalar::<_, Option<String>>("SELECT NULLIF(concat_ws(E'\n', NULLIF(k.address, ''), NULLIF(k.coords, '')), '') FROM billing_documents d JOIN coverage_checks k ON k.id = d.coverage_id WHERE d.id = $1")
                .bind(doc.id)
                .fetch_optional(&state.db)
                .await?
                .flatten()
                .or(site),
            _ => site,
        };
        if doc.service_line.as_deref() == Some("MANAGED") {
            // Barang dan jasa sekali bayar lunas; proyek di atas Rp 50 juta boleh bertahap.
            if !monthly {
                let id = lang == "id";
                let terms: String = sqlx::query_scalar("SELECT payment_terms::text FROM billing_documents WHERE id = $1").bind(doc.id).fetch_one(&state.db).await?;
                let project = doc.total > 50_000_000 && items.iter().any(|i| i.line_kind != "PERANGKAT");
                extra.payment = Some(match (project, terms.as_str()) {
                    (_, "DP70") => if id { "70% di muka, 30% saat dikirim" } else { "70% in advance, 30% on delivery" }.to_string(),
                    (true, "STAGED") => if id { "Bertahap 50/30/20" } else { "Staged 50/30/20" }.to_string(),
                    (true, _) if doc.accepted_at.is_none() => if id { "Lunas, atau bertahap 50/30/20" } else { "In full, or staged 50/30/20" }.to_string(),
                    _ => i18n::tr_in(lang, "One-time payment"),
                });
            }
            if let Some(v) = extra.location.take() {
                let v = v.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(", ");
                extra.sites.push(("Lokasi layanan", "Service location", v));
            }
        }
        if doc.service_line.as_deref() == Some("NETWORK") && !mrc_names.is_empty() {
            let (pop, point_b): (String, String) = sqlx::query_as("SELECT k.pop, k.point_b FROM billing_documents d JOIN coverage_checks k ON k.id = d.coverage_id WHERE d.id = $1")
                .bind(doc.id)
                .fetch_optional(&state.db)
                .await?
                .unwrap_or_default();
            let later = if lang == "id" { "Dicantumkan di SAC" } else { "Recorded in the SAC" };
            let or = |v: String, d: &str| if v.trim().is_empty() { d.to_string() } else { v };
            let place = extra.location.take().unwrap_or_default();
            let place = place.split_once('\n').map(|(a, c)| format!("{a} ({c})")).unwrap_or(place);
            // Titik A tidak dicetak di penawaran (rinciannya ada di SOF dan SAC).
            if extra.fiber && is_backhaul(&state.db, &mrc_names).await? {
                // Backhaul: lokasi layanan = titik interkoneksi pilihan pelanggan, titik B = last mile.
                extra.sites.push(("Lokasi layanan", "Service location", or(pop, later)));
                extra.sites.push(("Titik B", "Point B", or(place, "-")));
            } else if extra.fiber {
                extra.sites.push(("Lokasi layanan", "Service location", or(place, "-")));
            } else {
                extra.sites.push(("Lokasi layanan", "Service location", or(place.trim_start_matches("Titik interkoneksi ").to_string(), later)));
                extra.sites.push(("Titik B", "Point B", or(point_b, "-")));
            }
        }
    } else {
        if doc.is_recurring {
            let first = doc.issue_date.with_day(1).unwrap_or(doc.issue_date);
            let last = (first + chrono::Months::new(1)).pred_opt().unwrap_or(first);
            let mon = i18n::tr_in(lang, MONTHS[last.month0() as usize]);
            extra.period = Some(format!("1 – {} {mon} {}", last.day(), last.year()));
        }
        // Referensi = nomor penawaran asal (lewat layanan atau dokumen sumber), tanpa dobel.
        let mut refs: Vec<String> = sqlx::query_scalar(
            "SELECT q.doc_number FROM billing_documents q WHERE q.doc_number IS NOT NULL AND q.id IN (
                 SELECT s.quotation_id FROM billing_items i JOIN user_services s ON s.id = i.service_id WHERE i.document_id = $1
                 UNION SELECT sd.quotation_id FROM billing_documents d JOIN service_docs sd ON sd.id = d.source_doc_id WHERE d.id = $1
             ) ORDER BY q.doc_number",
        )
        .bind(doc.id)
        .fetch_all(&state.db)
        .await?;
        refs.truncate(4);
        extra.references = refs;
    }
    Ok(extra)
}

/// A sample quotation (dummy customer and items) printed with the given terms, for the S&K editor's preview.
pub async fn preview_quotation(state: &AppState, line: &str, points: Vec<String>) -> AppResult<Vec<u8>> {
    let head = Letterhead::load(&state.db, &state.cfg).await?;
    let today = (chrono::Utc::now() + chrono::Duration::hours(state.cfg.tz_offset_hours as i64)).date_naive();
    let (desc, price) = match line {
        "NETWORK" => ("Internet Dedicated 100 Mbps", 3_500_000),
        "MANAGED" => ("Managed Service", 1_000_000),
        _ => ("Colocation 1U", 900_000),
    };
    let dpp = price * 11 / 12;
    let vat = dpp * 12 / 100;
    let doc = BillingDoc {
        id: Uuid::nil(),
        doc_type: "QUO".into(),
        doc_number: Some("QUO-ENT/ATT/PRATINJAU".into()),
        status: "PENDING_APPROVAL".into(),
        issue_date: today,
        due_date: Some(today + chrono::Duration::days(14)),
        subtotal: price,
        dpp,
        vat,
        stamp_duty: 0,
        total: price + vat,
        notes: None,
        revision_note: None,
        is_recurring: false,
        created_at: chrono::Utc::now(),
        customer_id: None,
        customer_code: None,
        customer_type: "ENT".into(),
        customer_name: "PT Contoh Pelanggan".into(),
        service_line: Some(line.to_string()),
        paid_at: None,
        prospect_id: None,
        sent_at: None,
        accepted_at: None,
        accepted_via: None,
        accepted_name: None,
        dp70_allowed: false,
        install_days: None,
        work_months: None,
        install_date: None,
        bill_period: None,
    };
    let items = vec![BillingItem { description: desc.into(), quantity: rust_decimal::Decimal::ONE, unit_price: price, amount: price, line_kind: "MRC".into() }];
    let bill = BillTo { nik: None, npwp: None, address: None, phone: Some("+62 812-0000-0000".into()), contact_name: Some("Nama PIC".into()), contact_email: Some("pic@contoh.co.id".into()), contact_phone: None };
    let sk = if points.is_empty() { None } else { Some(points) };
    let colo = (line == "CLOUD").then(|| "1 A".to_string());
    let points_list = crate::settings::points_text(&crate::settings::CompanySettings::load(&state.db, &state.cfg).await?.interconnect_points);
    let extra = BillExtra { rows: vec![("SKU".into(), String::new(), String::new())], contact_name: Some("Nama PIC".into()), colo, split: matches!(line, "CLOUD" | "NETWORK"), points: points_list, ..Default::default() };
    let bytes = tokio::task::spawn_blocking(move || render(&doc, &items, &bill, "id", &head, sk, &extra))
        .await
        .map_err(|e| anyhow::anyhow!(e))?
        .map_err(|e| anyhow::anyhow!("pdf: {e}"))?;
    Ok(bytes)
}

fn doc_number_file(doc: &BillingDoc) -> String {
    let name = pdf_file_name(doc.doc_number.as_deref(), "document", &doc.customer_name);
    // Faktur tagihan yang sudah lunas: PAID-INV-…_NAMAPT.
    if doc.doc_type == "INV" && doc.status == "PAID" { format!("PAID-{name}") } else { name }
}

/// Nama file unduhan PDF tanpa spasi: `NOMOR_NAMAPT`, mis. `INV-ENT-ATT-26-12-0002_PTNusantaraDataPrima`.
/// Nomor: `/` dan karakter lain jadi `-`. Nama: hanya huruf dan angka (header HTTP hanya ASCII), maks. 80 karakter.
pub fn pdf_file_name(number: Option<&str>, fallback: &str, party: &str) -> String {
    let no: String = number.unwrap_or(fallback).chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    let name: String = party.chars().filter(|c| c.is_ascii_alphanumeric()).take(80).collect();
    if name.is_empty() { no } else { format!("{no}_{name}") }
}

/// Built-in PDF fonts only cover Latin-1; keep text printable.
/// Teks dua bahasa: Indonesia + Inggris dalam satu String. Tetap utuh saat digabung dengan `format!`,
/// lalu dipisah lagi saat digambar (`split_langs`).
pub fn bi(id: &str, en: &str) -> String {
    if id == en { id.to_string() } else { format!("\u{2}{id}\u{1}{en}\u{3}") }
}

thread_local! {
    /// Language of the PDF being drawn: `None` = both (the two columns of the MSA).
    static PDF_LANG: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

fn set_pdf_lang(lang: Option<&str>) {
    PDF_LANG.set(lang.map(|l| if l == "en" { "en" } else { "id" }));
}

/// (versi Indonesia, versi Inggris). Teks biasa sama di keduanya; dokumen satu bahasa mengisi keduanya sama.
fn split_langs(s: &str) -> (String, String) {
    let (id, en) = split_both(s);
    match PDF_LANG.get() {
        Some("en") => (en.clone(), en),
        Some(_) => (id.clone(), id),
        None => (id, en),
    }
}

fn split_both(s: &str) -> (String, String) {
    let (mut id, mut en, mut part) = (String::new(), String::new(), 0);
    for c in s.chars() {
        match c {
            '\u{2}' => part = 1,
            '\u{1}' => part = 2,
            '\u{3}' => part = 0,
            c => {
                if part != 2 {
                    id.push(c);
                }
                if part != 1 {
                    en.push(c);
                }
            }
        }
    }
    (id, en)
}

/// Tinggi minimum (mm) isi pertama sebuah blok, supaya judulnya tidak tertinggal sendirian.
fn first_height(block: Option<&SofBlock>) -> f32 {
    match block {
        Some(SofBlock::Items(rows)) => rows.first().map(|i| 12.0 + i.bullets.len() as f32 * 3.4).unwrap_or(0.0),
        Some(SofBlock::Boxes(_)) => 46.0,
        _ => 15.0,
    }
}

/// (Indonesia, Inggris) dari teks `bi`, tanpa memandang bahasa dokumen.
pub fn halves(s: &str) -> (String, String) {
    split_both(s)
}

/// Satu baris: "Indonesia / English" untuk judul dan label pendek.
fn inline(s: &str) -> String {
    let (id, en) = split_langs(s);
    if id == en { id } else { format!("{id} / {en}") }
}

/// Baris siap gambar, Indonesia dulu lalu Inggris (ditandai `true` = miring) di bawahnya.
fn runs(s: &str, size: f32, max_mm: f32) -> Vec<(String, bool)> {
    let (id, en) = split_langs(s);
    let wrap = |t: &str, ital: bool| t.lines().flat_map(|l| wrap_mm(if l.is_empty() { "-" } else { l }, size, max_mm)).map(move |l| (l, ital)).collect::<Vec<_>>();
    let mut out = wrap(&id, false);
    if en != id {
        out.extend(wrap(&en, true));
    }
    if out.is_empty() {
        out.push((String::new(), false));
    }
    out
}

fn ascii(s: &str) -> String {
    inline(s)
        .chars()
        .map(|c| match c {
            // WinAnsi (built-in Helvetica) has these; anything else outside ASCII becomes '?'.
            '—' | '–' | '·' | '×' | '÷' | '•' | '‘' | '’' | '“' | '”' => c,
            c if c.is_ascii() && !c.is_control() => c,
            _ => '?',
        })
        .collect()
}

/// Approximate Helvetica advance width (em) for right alignment and wrapping.
/// Glyph widths (1/1000 em) of the built-in Helvetica fonts for ASCII 32..=126, from the Adobe AFM files.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556,
    556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
const HELVETICA_BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611,
    975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556,
    333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611,
    611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

/// Exact width of a text run in millimetres (non-ASCII falls back to an average glyph).
fn width_mm(s: &str, size_pt: f32, bold: bool) -> f32 {
    let s = inline(s);
    let table = if bold { &HELVETICA_BOLD } else { &HELVETICA };
    let units: u32 = s
        .chars()
        .map(|c| match c {
            '·' | '‘' | '’' => 278,
            '×' | '÷' => 584,
            '•' => 350,
            '–' => 556,
            '—' => 1000,
            '“' | '”' => if bold { 500 } else { 333 },
            c => (c as u32).checked_sub(32).and_then(|i| table.get(i as usize)).map_or(556, |w| u32::from(*w)),
        })
        .sum();
    units as f32 / 1000.0 * size_pt * 0.352_778
}

/// Word wrap to a width in millimetres.
fn wrap_mm(s: &str, size: f32, max_mm: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in ascii(s).split_whitespace() {
        let cur = lines.last_mut().unwrap();
        let candidate = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if !cur.is_empty() && width_mm(&candidate, size, false) > max_mm {
            lines.push(word.to_string());
        } else {
            *cur = candidate;
        }
    }
    lines
}

/// Baris rata kanan-kiri: (teks, direnggangkan?). Baris terakhir tiap paragraf tetap rata kiri.
fn justified(text: &str, size: f32, width: f32) -> Vec<(String, bool)> {
    text.lines()
        .flat_map(|para| {
            let lines = wrap_mm(para, size, width);
            let last = lines.len();
            lines.into_iter().enumerate().map(move |(i, l)| (l, i + 1 < last))
        })
        .collect()
}

/// Pembagian S&K ke dua kolom: (akhir kolom kiri, akhir kolom kanan, selesai di halaman ini?).
/// `reserve` = ruang yang harus tersisa di bawahnya (tanda tangan, catatan).
fn split_columns(heights: &[f32], from: usize, room: f32, reserve: f32) -> (usize, usize, bool) {
    let n = heights.len();
    let (cut, column_h) = balance(&heights[from..]);
    if column_h + reserve <= room {
        return (from + cut.max(1), n, true);
    }
    // Belum muat: kolom diisi penuh; tiga poin terakhir ikut pindah supaya tanda tangan tidak sendirian.
    let limit = if reserve > 0.0 && n.saturating_sub(3) > from { n - 3 } else { n };
    let left_end = fill_column(heights, from, limit, room);
    (left_end, fill_column(heights, left_end, limit, room), false)
}

const INK: (f32, f32, f32) = (0.06, 0.09, 0.22);
const MUTED: (f32, f32, f32) = (0.36, 0.40, 0.50);
const RULE: f32 = 0.86;
const TINT: (f32, f32, f32) = (0.94, 0.96, 0.99);
/// Navy of the company letterhead (contacts, office names, separators).
const NAVY: (f32, f32, f32) = (0.09, 0.09, 0.34);

struct Pen<'a> {
    layer: PdfLayerReference,
    regular: &'a IndirectFontRef,
    bold: &'a IndirectFontRef,
    italic: &'a IndirectFontRef,
}

impl Pen<'_> {
    fn color(&self, (r, g, b): (f32, f32, f32)) {
        self.layer.set_fill_color(Color::Rgb(Rgb::new(r, g, b, None)));
    }
    fn text(&self, s: &str, size: f32, x: f32, y: f32, bold: bool) {
        self.layer.use_text(ascii(s), size, Mm(x), Mm(y), if bold { self.bold } else { self.regular });
    }
    fn stretched(&self, l: &str, stretch: bool, size: f32, x: f32, y: f32, width: f32) {
        let spaces = l.matches(' ').count();
        if stretch && spaces > 0 {
            let extra = (width - width_mm(l, size, false)).max(0.0);
            self.layer.set_word_spacing(extra * 2.834_646 / spaces as f32);
        }
        self.text(l, size, x, y, false);
        self.layer.set_word_spacing(0.0);
    }
    /// Gambar poin bernomor `from..left_end` di kolom kiri dan `left_end..end` di kolom kanan; hasilnya y terendah.
    #[allow(clippy::too_many_arguments)]
    fn term_columns(&self, points: &[Vec<(String, bool)>], from: usize, left_end: usize, end: usize, left: f32, y: f32, col_w: f32, size: f32, step: f32) -> f32 {
        let mut low = y;
        for (col, range) in [from..left_end, left_end..end].into_iter().enumerate() {
            let (x0, mut cy) = (left + col as f32 * (col_w + 6.0), y);
            for i in range {
                self.color(INK);
                self.right(&format!("{}.", i + 1), size, x0 + 4.2, cy, false);
                for (l, stretch) in &points[i] {
                    self.stretched(l, *stretch, size, x0 + 6.0, cy, col_w - 6.0);
                    cy -= step;
                }
                cy -= 0.8;
            }
            low = low.min(cy);
        }
        low
    }
    fn right(&self, s: &str, size: f32, x_right: f32, y: f32, bold: bool) {
        let s = ascii(s);
        self.text(&s, size, x_right - width_mm(&s, size, bold), y, bold);
    }
    /// Gambar hasil `runs`: baris Inggris miring dan abu.
    fn runs(&self, lines: &[(String, bool)], size: f32, x: f32, y: f32, step: f32, color: (f32, f32, f32), bold: bool) {
        for (i, (l, ital)) in lines.iter().enumerate() {
            let yy = y - i as f32 * step;
            if *ital {
                self.color(MUTED);
                self.layer.use_text(ascii(l), size, Mm(x), Mm(yy), self.italic);
            } else {
                self.color(color);
                self.text(l, size, x, yy, bold);
            }
        }
    }
    fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, gray: f32, thick: f32) {
        self.layer.set_outline_color(Color::Rgb(Rgb::new(gray, gray, gray, None)));
        self.layer.set_outline_thickness(thick);
        self.layer.add_line(Line { points: vec![(Point::new(Mm(x1), Mm(y1)), false), (Point::new(Mm(x2), Mm(y2)), false)], is_closed: false });
    }
    fn fill(&self, x: f32, y: f32, w: f32, h: f32, rgb: (f32, f32, f32)) {
        self.color(rgb);
        self.layer.add_rect(Rect::new(Mm(x), Mm(y), Mm(x + w), Mm(y + h)).with_mode(PaintMode::Fill));
    }
    fn frame(&self, x: f32, y: f32, w: f32, h: f32, gray: f32) {
        self.layer.set_outline_color(Color::Rgb(Rgb::new(gray, gray, gray, None)));
        self.layer.set_outline_thickness(0.6);
        self.layer.add_rect(Rect::new(Mm(x), Mm(y), Mm(x + w), Mm(y + h)).with_mode(PaintMode::Stroke));
    }
    fn logo(&self, line: Option<&str>, x: f32, y_top: f32, height_mm: f32) {
        let (bytes, w, h) = logo_for(line);
        self.jpeg(bytes, w, h, x, y_top - height_mm, height_mm);
    }
    /// Place raw RGB pixels with their bottom-left corner at (x, y), scaled to `height_mm`.
    fn raw_rgb(&self, img: &crate::signature::SigImage, x: f32, y: f32, height_mm: f32) {
        let image = Image::from(ImageXObject {
            width: Px(img.width),
            height: Px(img.height),
            color_space: ColorSpace::Rgb,
            bits_per_component: ColorBits::Bit8,
            interpolate: true,
            image_data: img.rgb.clone(),
            image_filter: None,
            smask: None,
            clipping_bbox: None,
        });
        let dpi = img.height as f32 * 25.4 / height_mm;
        image.add_to_layer(self.layer.clone(), ImageTransform { translate_x: Some(Mm(x)), translate_y: Some(Mm(y)), dpi: Some(dpi), ..Default::default() });
    }
    /// Place a JPEG with its bottom-left corner at (x, y), scaled to `height_mm`.
    fn jpeg(&self, bytes: &[u8], w: usize, h: usize, x: f32, y: f32, height_mm: f32) {
        let image = Image::from(ImageXObject {
            width: Px(w),
            height: Px(h),
            color_space: ColorSpace::Rgb,
            bits_per_component: ColorBits::Bit8,
            interpolate: true,
            image_data: bytes.to_vec(),
            image_filter: Some(ImageFilter::DCT),
            smask: None,
            clipping_bbox: None,
        });
        // At `dpi`, w px = w / dpi * 25.4 mm; pick the dpi that yields the requested height.
        let dpi = h as f32 * 25.4 / height_mm;
        image.add_to_layer(
            self.layer.clone(),
            ImageTransform { translate_x: Some(Mm(x)), translate_y: Some(Mm(y)), dpi: Some(dpi), ..Default::default() },
        );
    }
}

#[allow(dead_code)]
fn kind_label(kind: &str) -> &'static str {
    match kind {
        "MRC" => "MRC",
        "OTC" => "NRC",
        "JASA" => "Service fee",
        "PERANGKAT" => "Device price",
        _ => "",
    }
}

fn line_name(line: Option<&str>) -> &'static str {
    match line {
        Some("CLOUD") => "Wise Cloud",
        Some("NETWORK") => "Wise Network",
        Some("MANAGED") => "Wise Managed",
        _ => "Wise Zone",
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Extra data for the printed quotation/invoice (canvas "Dokumen Cetak"): SKU, product description and service meta per
/// line, signer, payment/location (quotation), period/references (invoice).
#[derive(Default)]
pub struct BillExtra {
    /// Tata letak penawaran Cloud dan Network: satuan, jenis NRC/MRC, dua kotak total, S&K dua kolom.
    pub split: bool,
    /// Network fiber optik: diserahkan di lokasi pelanggan (selain itu di titik interkoneksi).
    pub fiber: bool,
    pub backhaul: bool,
    pub transit: bool,
    /// Titik interkoneksi dari Pengaturan, sudah dirangkai untuk S&K.
    pub points: String,
    /// Penawaran colocation: daya bawaan produk ("10 A"); `None` = bukan colocation.
    pub colo: Option<String>,
    /// Per item: (SKU, product description, meta line e.g. "Wise Cloud, SVC-26-00004").
    pub rows: Vec<(String, String, String)>,
    /// Satuan jumlah tiap baris, dari produk.
    pub uoms: Vec<Option<String>>,
    /// Nama merek pelanggan perorangan (penawaran), dicetak di bawah nama.
    pub brand: Option<String>,
    /// Target aktif dari isian inquiry pelanggan (penawaran).
    pub target: Option<String>,
    /// Harga daya tambahan per 1 A, dari produk kelebihan daya.
    pub power_price: Option<i64>,
    pub contact_name: Option<String>,
    pub signer: Option<(String, String, Option<crate::signature::SigImage>)>,
    pub payment: Option<String>,
    pub location: Option<String>,
    /// Network: baris lokasi (label id, label en, isi).
    pub sites: Vec<(&'static str, &'static str, String)>,
    pub period: Option<String>,
    pub references: Vec<String>,
}

/// Wise Network fiber optik dikenali dari nama layanan bulanan atau kategorinya (fiber, serat, Metro Ethernet).
pub async fn is_fiber(db: &sqlx::PgPool, mrc_names: &[&str]) -> Result<bool, sqlx::Error> {
    match category_need(db, mrc_names).await?.as_deref() {
        Some(need) => Ok(matches!(need, "FIBER" | "BACKHAUL")),
        None => named_like(db, mrc_names, &["fiber", "fibre", "serat", "metro"]).await,
    }
}

/// Backhaul menghubungkan titik interkoneksi (A) dengan last mile pelanggan (B).
pub async fn is_backhaul(db: &sqlx::PgPool, mrc_names: &[&str]) -> Result<bool, sqlx::Error> {
    match category_need(db, mrc_names).await?.as_deref() {
        Some(need) => Ok(need == "BACKHAUL"),
        None => named_like(db, mrc_names, &["backhaul"]).await,
    }
}

/// Kebutuhan lokasi yang diatur di kategori produk Network yang ditagih, bila ada.
async fn category_need(db: &sqlx::PgPool, mrc_names: &[&str]) -> Result<Option<String>, sqlx::Error> {
    let names: Vec<String> = mrc_names.iter().map(|n| n.trim().to_lowercase()).collect();
    sqlx::query_scalar("SELECT c.location_need FROM products p JOIN product_categories c ON c.id = p.category_id WHERE lower(p.name) = ANY($1) AND c.service_line = 'NETWORK' AND c.location_need <> '' ORDER BY c.location_need LIMIT 1")
        .bind(&names)
        .fetch_optional(db)
        .await
}

async fn named_like(db: &sqlx::PgPool, mrc_names: &[&str], words: &[&str]) -> Result<bool, sqlx::Error> {
    let names: Vec<String> = mrc_names.iter().map(|n| n.trim().to_lowercase()).collect();
    let categories: Vec<String> = sqlx::query_scalar("SELECT lower(c.name) FROM products p JOIN product_categories c ON c.id = p.category_id WHERE lower(p.name) = ANY($1)")
        .bind(&names)
        .fetch_all(db)
        .await?;
    Ok(names.iter().chain(&categories).any(|n| words.iter().any(|w| n.contains(w))))
}

/// "A, B, atau C".
pub fn join_or(list: &[String]) -> String {
    match list {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} atau {b}"),
        [head @ .., last] => format!("{}, atau {last}", head.join(", ")),
    }
}

/// Titik bagi dua kolom yang paling seimbang: (jumlah poin di kiri, tinggi kolom tertinggi).
fn balance(heights: &[f32]) -> (usize, f32) {
    (0..=heights.len()).map(|c| (c, heights[..c].iter().sum::<f32>().max(heights[c..].iter().sum()))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 0.0))
}

/// Indeks akhir (eksklusif) poin yang muat dalam satu kolom setinggi `room`.
fn fill_column(heights: &[f32], from: usize, limit: usize, room: f32) -> usize {
    let mut used = 0.0;
    from + heights[from..limit].iter().take_while(|h| { used += **h; used <= room }).count()
}

/// Poin `[fiber]` hanya untuk fiber optik, `[interkoneksi]` hanya untuk bandwidth internet, `[backhaul]` hanya untuk backhaul, `[internet]` selain backhaul.
pub fn net_terms(points: &[String], fiber: bool, backhaul: bool, interconnect: &str) -> Vec<String> {
    points
        .iter()
        .filter_map(|p| {
            if let Some(rest) = p.strip_prefix("[fiber] ") {
                fiber.then_some(rest)
            } else if let Some(rest) = p.strip_prefix("[interkoneksi] ") {
                (!fiber).then_some(rest)
            } else if let Some(rest) = p.strip_prefix("[backhaul] ") {
                backhaul.then_some(rest)
            } else if let Some(rest) = p.strip_prefix("[internet] ") {
                (!backhaul).then_some(rest)
            } else {
                Some(p.as_str())
            }
        })
        .map(|p| p.replace("{titik_interkoneksi}", interconnect))
        .collect()
}

/// Poin S&K Wise Managed bertanda jenis (`[bulanan]`, `[jasa]`, `[proyek]`, `[barang]`, boleh digabung dengan koma)
/// hanya dicetak bila penawaran memuat jenis itu. Proyek = jasa tanpa biaya bulanan dengan total di atas Rp 50 juta.
pub fn managed_terms(points: &[String], kinds: &[&str], total: i64, work_months: i16) -> Vec<String> {
    let monthly = kinds.contains(&"MRC");
    let goods = kinds.contains(&"PERANGKAT");
    let service = kinds.iter().any(|k| !matches!(*k, "MRC" | "PERANGKAT"));
    let project = service && !monthly && total > 50_000_000;
    let has = |tag: &str| match tag {
        "bulanan" => monthly,
        "barang" => goods,
        "jasa" => service && !project,
        "proyek" => project,
        _ => false,
    };
    points
        .iter()
        .filter_map(|p| match p.strip_prefix('[').and_then(|r| r.split_once("] ")) {
            Some((tags, rest)) if tags.split(',').all(|t| matches!(t, "bulanan" | "barang" | "jasa" | "proyek")) => tags.split(',').any(has).then_some(rest),
            _ => Some(p.as_str()),
        })
        .map(|p| p.replace("{lama_pengerjaan}", &work_months.to_string()))
        .collect()
}

/// Target aktif yang diisi pelanggan di inquiry penawaran ini.
pub async fn inquiry_target(db: &sqlx::PgPool, quotation: uuid::Uuid) -> Result<Option<String>, sqlx::Error> {
    let t: Option<Option<String>> = sqlx::query_scalar(
        "SELECT NULLIF(btrim(target), '') FROM (SELECT target, created_at FROM service_inquiries WHERE quotation_id = $1
         UNION ALL SELECT target, created_at FROM pre_orders WHERE quotation_id = $1) x WHERE btrim(target) <> '' ORDER BY created_at DESC LIMIT 1")
        .bind(quotation)
        .fetch_optional(db)
        .await?;
    Ok(t.flatten())
}

/// Indonesian number words ("lima juta lima ratus ribu").
pub fn terbilang(n: i64) -> String {
    const S: [&str; 12] = ["", "satu", "dua", "tiga", "empat", "lima", "enam", "tujuh", "delapan", "sembilan", "sepuluh", "sebelas"];
    fn words(n: u64) -> String {
        match n {
            0..=11 => S[n as usize].to_string(),
            12..=19 => format!("{} belas", S[(n - 10) as usize]),
            20..=99 => format!("{} puluh {}", S[(n / 10) as usize], words(n % 10)),
            100..=199 => format!("seratus {}", words(n - 100)),
            200..=999 => format!("{} ratus {}", S[(n / 100) as usize], words(n % 100)),
            1000..=1999 => format!("seribu {}", words(n - 1000)),
            2000..=999_999 => format!("{} ribu {}", words(n / 1000), words(n % 1000)),
            1_000_000..=999_999_999 => format!("{} juta {}", words(n / 1_000_000), words(n % 1_000_000)),
            1_000_000_000..=999_999_999_999 => format!("{} miliar {}", words(n / 1_000_000_000), words(n % 1_000_000_000)),
            _ => format!("{} triliun {}", words(n / 1_000_000_000_000), words(n % 1_000_000_000_000)),
        }
    }
    if n == 0 {
        return "nol rupiah".into();
    }
    let w = words(n.unsigned_abs());
    let w = w.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{}{} rupiah", if n < 0 { "minus " } else { "" }, w)
}

fn in_words(lang: &str, n: i64) -> String {
    if lang == "id" { terbilang(n) } else { words_en(n) }
}

fn words_en(n: i64) -> String {
    const S: [&str; 20] = ["", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const T: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    fn words(n: u64) -> String {
        match n {
            0..=19 => S[n as usize].to_string(),
            20..=99 if n % 10 == 0 => T[(n / 10) as usize].to_string(),
            20..=99 => format!("{}-{}", T[(n / 10) as usize], S[(n % 10) as usize]),
            100..=999 => format!("{} hundred {}", S[(n / 100) as usize], words(n % 100)),
            1000..=999_999 => format!("{} thousand {}", words(n / 1000), words(n % 1000)),
            1_000_000..=999_999_999 => format!("{} million {}", words(n / 1_000_000), words(n % 1_000_000)),
            1_000_000_000..=999_999_999_999 => format!("{} billion {}", words(n / 1_000_000_000), words(n % 1_000_000_000)),
            _ => format!("{} trillion {}", words(n / 1_000_000_000_000), words(n % 1_000_000_000_000)),
        }
    }
    if n == 0 {
        return "zero rupiah".into();
    }
    let w = words(n.unsigned_abs()).split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{}{} rupiah", if n < 0 { "minus " } else { "" }, w)
}

fn render(doc: &BillingDoc, items: &[BillingItem], bill: &BillTo, lang: &str, head: &Letterhead, sk: Option<Vec<String>>, x: &BillExtra) -> Result<Vec<u8>, printpdf::Error> {
    set_pdf_lang(Some(lang));
    let t = |s: &str| i18n::tr_in(lang, s);
    let fmt = |d: chrono::NaiveDate| {
        let m = i18n::tr_in(lang, MONTHS[chrono::Datelike::month0(&d) as usize]);
        format!("{:02} {} {}", chrono::Datelike::day(&d), m, chrono::Datelike::year(&d))
    };
    let ent = doc.customer_type == "ENT";
    let no_vat = ent && doc.service_line.as_deref() == Some("NETWORK") && doc.vat == 0 && doc.subtotal > 0;
    let paid = doc.doc_type == "INV" && doc.status == "PAID";
    let quo = doc.doc_type == "QUO";
    let number = doc.doc_number.clone().unwrap_or_default();
    let (pdf, p1, l1) = PdfDocument::new(number.clone(), Mm(210.0), Mm(297.0), "page");
    let regular = pdf.add_builtin_font(BuiltinFont::Helvetica)?;
    let bold = pdf.add_builtin_font(BuiltinFont::HelveticaBold)?;
    let italic = pdf.add_builtin_font(BuiltinFont::HelveticaOblique)?;
    let mut layers = vec![pdf.get_page(p1).get_layer(l1)];
    let mut pen = Pen { layer: layers[0].clone(), regular: &regular, bold: &bold, italic: &italic };
    let (left, right) = (18.0_f32, 191.0_f32);
    // Penawaran Cloud dan Network dipadatkan supaya muat satu halaman.
    let bottom = 47.0_f32;
    let top = 246.0_f32;
    let label = match doc.doc_type.as_str() {
        // Judul dan nama dokumen selalu bahasa Inggris (keputusan 25 Des 2026).
        "QUO" => "QUOTATION".to_string(),
        "INV" if paid => "PAID INVOICE".to_string(),
        "INV" => "INVOICE".to_string(),
        _ => doc_label(&doc.doc_type).to_uppercase(),
    };
    macro_rules! new_page {
        () => {{
            let (p, l) = pdf.add_page(Mm(210.0), Mm(297.0), "page");
            let layer = pdf.get_page(p).get_layer(l);
            layers.push(layer.clone());
            pen = Pen { layer, regular: &regular, bold: &bold, italic: &italic };
            top
        }};
    }

    // ── Kepada (left) and facts (right)
    let mut y = top;
    pen.color(NAVY);
    pen.text(&t("To"), 7.6, left, y, true);
    let mut ly = y - 4.4;
    pen.color(INK);
    // Tata letak padat (Cloud/Network): jarak baris kepala dirapatkan supaya pelanggan terdaftar tetap satu halaman.
    let step = 4.1;
    let mut line = |pen: &Pen, s: &str, b: bool| {
        pen.text(s, 7.6, left, ly, b);
        ly -= step;
    };
    if let Some(n) = x.contact_name.as_deref().filter(|n| !n.is_empty()) {
        // Perorangan: kontak = pelanggan sendiri, jangan dicetak dua kali.
        if n != doc.customer_name {
            line(&pen, n, false);
        }
    }
    line(&pen, &doc.customer_name, true);
    if let Some(brand) = x.brand.as_deref() {
        line(&pen, brand, false);
    }
    if let Some(code) = doc.customer_code.as_deref() {
        line(&pen, code, false);
    }
    if let Some(a) = bill.address.as_deref() {
        for l in a.lines().flat_map(|l| wrap_mm(l, 7.6, 95.0)).take(4) {
            line(&pen, &l, false);
        }
    }
    if ent {
        if let Some(n) = bill.npwp.as_deref().filter(|n| !n.is_empty()) {
            line(&pen, &format!("NPWP {n}"), false);
        }
    } else if let Some(n) = bill.nik.as_deref() {
        line(&pen, &format!("NIK {n}"), false);
    }
    let phone = bill.phone.as_deref().or(bill.contact_phone.as_deref()).filter(|p| !p.is_empty());
    let email = bill.contact_email.as_deref().filter(|e| !e.is_empty());
    if let Some(p) = phone {
        line(&pen, &crate::util::intl_phone(p), false);
    }
    if let Some(e) = email {
        line(&pen, e, false);
    }
    let valid_until = doc.due_date.unwrap_or(doc.issue_date + chrono::Duration::days(14));
    let mut facts: Vec<(String, Vec<String>)> = vec![(t("Service line"), vec![line_name(doc.service_line.as_deref()).to_string()])];
    if quo {
        facts.push((t("Valid until"), vec![fmt(valid_until)]));
    } else {
        if let Some(p) = &x.period {
            facts.push((t("Period"), vec![p.clone()]));
        }
        if !paid && !x.references.is_empty() {
            facts.push((t("Reference"), x.references.clone()));
        }
        if paid {
            if let Some(d) = doc.paid_at {
                facts.push((t("Paid"), vec![fmt((d + chrono::Duration::hours(7)).date_naive())]));
            }
        } else if let Some(d) = doc.due_date {
            facts.push((t("Due date"), vec![fmt(d)]));
        }
    }
    let mut fy = y;
    for (k, vs) in &facts {
        pen.color(NAVY);
        pen.right(k, 7.6, right, fy, true);
        pen.color(INK);
        for v in vs {
            fy -= 4.1;
            pen.right(v, 7.6, right, fy, false);
        }
        fy -= 5.4;
    }
    y = ly.min(fy + 1.3) - 4.0;

    // ── Item table (navy head): No | Deskripsi (SKU kecil di bawah) | Jml | Harga Satuan | Disc | Jumlah
    let split = quo && x.split;
    let (c_no, c_sku, c_desc, c_qty, c_unit, c_disc, c_amt) = (left + 1.8, left + 9.0, left + 32.0, if split { 118.0 } else { 131.0 }, if split { 166.0 } else { 156.0 }, 168.5, right - 1.8);
    let desc_w = c_qty - 10.0 - c_desc;
    let table_head = |pen: &Pen, y: f32| {
        pen.fill(left, y - 7.6, right - left, 7.6, NAVY);
        pen.color((1.0, 1.0, 1.0));
        let by = y - 5.0;
        pen.text("No", 7.3, c_no, by, true);
        pen.text("SKU", 7.3, c_sku, by, true);
        pen.text(&t("Description"), 7.3, c_desc, by, true);
        pen.right(&t("Qty"), 7.3, c_qty, by, true);
        if split {
            pen.text(&t("Unit"), 7.3, c_qty + 4.0, by, true);
            pen.text(&t("Type"), 7.3, c_qty + 19.0, by, true);
        }
        pen.right(&t("Unit price"), 7.3, c_unit, by, true);
        if !split {
            pen.right("Disc", 7.3, c_disc, by, true);
        }
        pen.right(&t("Amount"), 7.3, c_amt, by, true);
    };
    // Cloud: biaya sekali bayar (NRC) dan bulanan (MRC) terpisah, masing-masing dengan totalnya.
    let pick = |mrc: bool| (0..items.len()).filter(|i| (items[*i].line_kind == "MRC") == mrc).collect::<Vec<_>>();
    let mut groups: Vec<(Option<bool>, Vec<usize>)> = if split {
        vec![(Some(false), pick(false)), (Some(true), pick(true))]
    } else {
        vec![(None, (0..items.len()).collect())]
    };
    groups.retain(|g| !g.1.is_empty());
    table_head(&pen, y);
    y -= 7.6 + 5.4;
    // Jenis (NRC/MRC) ada di kolomnya sendiri, jadi tanpa baris judul; nomor berlanjut.
    let mut no = 0;
    for (_, list) in groups.iter() {
    for idx in list.iter() {
        let n = no;
        no += 1;
        let item = &items[*idx];
        let (sku, pdesc, meta) = x.rows.get(*idx).cloned().unwrap_or_default();
        let desc = wrap_mm(&item.description, 7.6, desc_w);
        let sku = if matches!(sku.as_str(), "" | "MRC" | "OTC" | "JASA" | "BRG") { String::new() } else { sku };
        // Deskripsi produk: satu baris = satu poin.
        let mut sub: Vec<String> = Vec::new();
        let points: Vec<&str> = pdesc.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if split && item.line_kind == "MRC" && !points.is_empty() {
            sub.push(if lang == "id" { "Rincian:".into() } else { "Details:".into() });
            for point in &points {
                for (k, l) in wrap_mm(point, 6.6, desc_w - 3.0).into_iter().enumerate() {
                    sub.push(if k == 0 { format!("\u{2022} {l}") } else { format!("   {l}") });
                }
            }
        } else if !split {
            sub.extend(points.iter().flat_map(|l| wrap_mm(l, 6.6, desc_w)));
        }
        if !meta.is_empty() {
            sub.push(meta);
        }
        let h = desc.len() as f32 * 3.8 + sub.len() as f32 * 3.3 + 4.0;
        if y - h < bottom + 4.0 {
            y = new_page!();
            table_head(&pen, y);
            y -= 7.6 + 5.4;
        }
        pen.color(INK);
        pen.text(&(n + 1).to_string(), 7.6, c_no, y, false);
        let mut ry = y;
        for l in &desc {
            pen.text(l, 7.6, c_desc, ry, false);
            ry -= 3.8;
        }
        pen.color(MUTED);
        pen.text(if sku.is_empty() { "-" } else { &sku }, 7.0, c_sku, y, false);
        for l in &sub {
            let indent = if l.starts_with("   ") { 2.0 } else { 0.0 };
            pen.text(l.trim_start(), 6.6, c_desc + indent, ry + 0.4, false);
            ry -= 3.3;
        }
        pen.color(INK);
        pen.right(&item.quantity.normalize().to_string(), 7.6, c_qty, y, false);
        if split {
            pen.text(x.uoms.get(*idx).and_then(|u| u.as_deref()).unwrap_or("unit"), 7.6, c_qty + 4.0, y, false);
            pen.text(if item.line_kind == "MRC" { "MRC" } else { "NRC" }, 7.6, c_qty + 19.0, y, false);
        }
        pen.right(&format_idr(item.unit_price), 7.6, c_unit, y, false);
        pen.color(MUTED);
        if !split {
            pen.right("-", 7.6, c_disc, y, false);
        }
        pen.color(INK);
        pen.right(&format_idr(item.amount), 7.6, c_amt, y, false);
        let sep = ry + 1.2;
        pen.line(left, sep, right, sep, RULE, 0.3);
        y = sep - if split { 4.2 } else { 5.2 };
    }

    // ── Payment/location (quotation, left) and totals (right)
    }

    let sums = calc::Totals { subtotal: doc.subtotal, dpp: doc.dpp, vat: doc.vat, stamp_duty: doc.stamp_duty, total: doc.total };
    let mut rows: Vec<(String, i64)> = vec![(t("Subtotal"), sums.subtotal)];
    if ent && !no_vat {
        // Partnership: PPN hanya atas instalasi.
        let partial = sums.dpp + 1 < sums.subtotal * 11 / 12;
        rows.push((t(if partial { "Installation DPP (11/12)" } else { "DPP (11/12)" }), sums.dpp));
        rows.push((t(if partial { "Installation PPN 12%" } else { "PPN 12%" }), sums.vat));
    }
    if sums.stamp_duty > 0 {
        rows.push((t("Stamp duty"), sums.stamp_duty));
    }
    let tot_h = rows.len() as f32 * 4.4 + if split { 30.0 } else { 14.0 };
    if y - tot_h < bottom {
        y = new_page!();
    }
    y -= 0.8;
    // Cloud: NRC dan MRC dijumlah jadi satu; labelnya menyebut bahwa MRC yang dihitung hanya bulan pertama.
    let mixed = split && items.iter().any(|i| i.line_kind == "MRC") && items.iter().any(|i| i.line_kind != "MRC");
    let tl = if mixed { 112.0 } else { 128.0 };
    // Network: lokasi layanan (alamat fiber atau titik interkoneksi) satu baris penuh di atas keterangan lain.
    for (id, en, v) in &x.sites {
        pen.color(INK);
        pen.text(if lang == "id" { id } else { en }, 7.6, left, y, false);
        pen.text(":", 7.6, left + 25.0, y, false);
        for l in wrap_mm(v, 7.6, right - left - 28.0).into_iter().take(2) {
            pen.text(&l, 7.6, left + 27.5, y, false);
            y -= 3.9;
        }
    }
    if !x.sites.is_empty() {
        y -= 0.5;
    }
    let block_top = y;
    if quo && !split {
        let mut qy = y;
        for (k, v) in [(t("Payment"), x.payment.clone()), (t("Service location"), x.location.clone())] {
            let Some(v) = v.filter(|v| !v.is_empty()) else { continue };
            pen.color(NAVY);
            pen.text(&k, 7.6, left, qy, true);
            pen.color(INK);
            for l in v.lines().flat_map(|l| wrap_mm(l, 7.6, 70.0)).take(4) {
                pen.text(&l, 7.6, left + 25.0, qy, false);
                qy -= 3.9;
            }
            qy -= 0.8;
        }
    }
    // Cloud: target aktif (dari inquiry) dan periode pembayaran di kiri total (titik dua sejajar). Lokasi layanan milik Network.
    if split {
        let id = lang == "id";
        let pay = match doc.bill_period.as_deref() {
            Some("QUARTERLY") => if id { "Triwulan" } else { "Quarterly" },
            Some("SEMIANNUAL") => if id { "Semester" } else { "Half-yearly" },
            Some("ANNUAL") => if id { "Tahunan" } else { "Yearly" },
            _ => if id { "Bulanan" } else { "Monthly" },
        };
        let mut facts = Vec::new();
        if let Some(v) = &x.target {
            // Isian lama berupa teks bebas dicetak apa adanya.
            let v = chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").map(&fmt).unwrap_or_else(|_| v.to_string());
            facts.push((if id { "Target aktif" } else { "Activation target" }, v));
        }
        if items.iter().any(|i| i.line_kind == "MRC") {
            facts.push((if id { "Pembayaran" } else { "Payment" }, pay.to_string()));
        } else if doc.service_line.as_deref() == Some("MANAGED") {
            facts.push((if id { "Pembayaran" } else { "Payment" }, x.payment.clone().unwrap_or_default()));
        }
        let mut qy = y;
        pen.color(INK);
        // Dengan dua kotak biaya, keterangan sebaris: masing-masing sejajar dengan kotaknya.
        let side_by_side = mixed && sums.stamp_duty == 0;
        for (n, (k, v)) in facts.into_iter().enumerate() {
            let x0 = if side_by_side { left + n as f32 * ((right - left - 6.0) / 2.0 + 6.0) } else { left };
            pen.text(k, 7.6, x0, qy, false);
            pen.text(":", 7.6, x0 + 25.0, qy, false);
            for l in v.lines().flat_map(|l| wrap_mm(l, 7.6, 60.0)).take(3) {
                pen.text(&l, 7.6, x0 + 27.5, qy, false);
                qy -= 3.9;
            }
            qy -= 0.5;
            if side_by_side {
                qy = y;
            }
        }
    }
    let mrc: i64 = items.iter().filter(|i| i.line_kind == "MRC").map(|i| i.amount).sum();
    if mixed && sums.stamp_duty == 0 {
        // Cloud: NRC (sekali bayar) dan MRC (per bulan) dijumlah terpisah dalam dua kotak berdampingan.
        let part = |v: i64| if sums.subtotal > 0 { ((v as i128 * mrc as i128 + sums.subtotal as i128 / 2) / sums.subtotal as i128) as i64 } else { 0 };
        let nrc = sums.subtotal - mrc;
        let (mut a, mut b): (Vec<(String, i64)>, Vec<(String, i64)>) = (vec![(t("Subtotal"), nrc)], vec![(t("Subtotal"), mrc)]);
        let (mut nrc_total, mut mrc_total) = (nrc, mrc);
        if ent && !no_vat {
            let (dpp, vat) = (part(sums.dpp), part(sums.vat));
            a.extend([(t("DPP (11/12)"), sums.dpp - dpp), (t("PPN 12%"), sums.vat - vat)]);
            b.extend([(t("DPP (11/12)"), dpp), (t("PPN 12%"), vat)]);
            nrc_total += sums.vat - vat;
            mrc_total += vat;
        }
        // Kotak MRC memuat satu kali tagihan: biaya sebulan × lama periode pembayaran.
        let (months, period) = match doc.bill_period.as_deref() {
            Some("QUARTERLY") => (3, if lang == "id" { "MRC (triwulan)" } else { "MRC (quarterly)" }),
            Some("SEMIANNUAL") => (6, if lang == "id" { "MRC (semester)" } else { "MRC (half-yearly)" }),
            Some("ANNUAL") => (12, if lang == "id" { "MRC (tahunan)" } else { "MRC (yearly)" }),
            _ => (1, if lang == "id" { "MRC (bulanan)" } else { "MRC (monthly)" }),
        };
        if months > 1 {
            let line = calc::Line { description: String::new(), quantity: months.into(), unit_price: mrc };
            let s = calc::compute_totals(&[line], ent && !no_vat);
            b = vec![(format!("{} ({months} × {})", t("Subtotal"), format_idr(mrc)), s.subtotal)];
            if ent && !no_vat {
                b.extend([(t("DPP (11/12)"), s.dpp), (t("PPN 12%"), s.vat)]);
            }
            mrc_total = s.total;
        }
        let gap = 6.0_f32;
        let w = (right - left - gap) / 2.0;
        // Kotak di bawah baris waktu aktif dan pembayaran.
        let top = block_top - 2.8;
        let words: Vec<Vec<String>> = [nrc_total, mrc_total].iter().map(|v| wrap_mm(&format!("{}: {}", t("In words"), in_words(lang, *v)), 6.6, w - 5.0)).collect();
        let h = 5.0 + a.len() as f32 * 3.9 + 5.6 + words.iter().map(|l| l.len()).max().unwrap_or(1) as f32 * 3.1 + 2.0;
        for (k, (title, rows, total)) in [
            (if lang == "id" { "NRC (sekali bayar)" } else { "NRC (one-time)" }, &a, nrc_total),
            (period, &b, mrc_total),
        ]
        .into_iter()
        .enumerate()
        {
            let x0 = left + k as f32 * (w + gap);
            let x1 = x0 + w;
            for (ax, ay, bx, by) in [(x0, top, x1, top), (x0, top - h, x1, top - h), (x0, top, x0, top - h), (x1, top, x1, top - h)] {
                pen.line(ax, ay, bx, by, RULE, 0.3);
            }
            let mut yy = top - 4.0;
            pen.color(NAVY);
            pen.text(title, 7.6, x0 + 2.5, yy, true);
            yy -= 4.8;
            pen.color(INK);
            for (label, v) in rows {
                pen.text(label, 7.6, x0 + 2.5, yy, false);
                pen.right(&format_idr(*v), 7.6, x1 - 2.5, yy, false);
                yy -= 3.9;
            }
            pen.line(x0 + 1.5, yy + 2.8, x1 - 1.5, yy + 2.8, 0.2, 0.4);
            yy -= 0.6;
            pen.color(NAVY);
            pen.text(&t("Total"), 7.8, x0 + 2.5, yy, true);
            pen.right(&format_idr(total), 7.8, x1 - 2.5, yy, true);
            yy -= 4.6;
            pen.color(MUTED);
            for l in &words[k] {
                pen.layer.use_text(ascii(l), 6.6, Mm(x0 + 2.5), Mm(yy), &italic);
                yy -= 3.1;
            }
        }
        y = top - h - 2.0;
    } else {
        for (k, v) in &rows {
            pen.color(INK);
            pen.text(k, 7.6, tl, y, false);
            pen.right(&format_idr(*v), 7.6, right - 1.8, y, false);
            y -= 4.4;
        }
        pen.line(tl - 1.5, y + 2.6, right, y + 2.6, 0.2, 0.4);
        y -= 0.6;
        pen.color(NAVY);
        let total_label = match (mixed, lang == "id") {
            (true, true) => "Total (NRC + MRC 1 bulan)".to_string(),
            (true, false) => "Total (NRC + 1 month MRC)".to_string(),
            _ => t("Total"),
        };
        pen.text(&total_label, 7.8, tl, y, true);
        pen.right(&format_idr(sums.total), 7.8, right - 1.8, y, true);
        y -= 5.6;
        pen.color(MUTED);
        let words = format!("{}: {}", t("In words"), in_words(lang, sums.total));
        for l in wrap_mm(&words, 6.8, right - tl + 30.0) {
            pen.layer.use_text(ascii(&l), 6.8, Mm(right - width_mm(&l, 6.8, false) - 1.0), Mm(y), &italic);
            y -= 3.4;
        }
    }
    if paid {
        // Cap LUNAS di kiri total (kanvas).
        let (sx, sy) = (left + 14.0, block_top - 20.0);
        pen.layer.set_outline_color(Color::Rgb(Rgb::new(0.38, 0.72, 0.55, None)));
        pen.layer.set_outline_thickness(1.6);
        pen.layer.add_rect(Rect::new(Mm(sx), Mm(sy), Mm(sx + 42.0), Mm(sy + 13.0)).with_mode(PaintMode::Stroke));
        pen.color((0.38, 0.72, 0.55));
        pen.text(if lang == "id" { "LUNAS" } else { "PAID" }, 22.0, sx + 6.0, sy + 3.6, true);
        // Isi di bawahnya (catatan, ketentuan) tidak boleh tertimpa cap.
        y = y.min(sy - 2.0);
    }
    y -= 3.0;

    // ── Terms (quotation: S&K template; invoice: payment terms)
    let terms: Vec<String> = if quo {
        let mut v: Vec<String> = Vec::new();
        match sk.clone().filter(|p| !p.is_empty()) {
            Some(p) => {
                if lang != "id" {
                    v.push("The terms below are given in Indonesian, the governing language of this quotation.".into());
                }
                let valid_days = (valid_until - doc.issue_date).num_days();
                let price = x.power_price.map(|p| format!(" sebesar {} per 1 A", format_idr(p))).unwrap_or_default();
                let p: Vec<String> = p.iter().map(|s| s.replace("{harga_daya}", &price)).collect();
                let mut p = net_terms(&p, x.fiber, x.backhaul, &x.points);
                if doc.service_line.as_deref() == Some("MANAGED") {
                    let kinds: Vec<&str> = items.iter().map(|i| i.line_kind.as_str()).collect();
                    p = managed_terms(&p, &kinds, doc.total, doc.work_months.unwrap_or(3));
                }
                v.extend(doc_terms(&p, x.colo.as_deref(), doc.install_days.or(x.transit.then_some(30))).iter().map(|x| {
                    let x = fill_terms(x, valid_days, head.due_days(doc.service_line.as_deref()));
                    if ent { x } else { personal_terms(&x) }
                }))
            }
            None => v.push(t(if ent { "This quotation becomes binding once signed by both parties." } else { "This quotation becomes binding once you approve it in the Wise Zone portal." })),
        }
        v
    } else if !paid {
        let days = head.due_days(doc.service_line.as_deref());
        if lang == "id" {
            vec![
                format!("Pembayaran wajib dilakukan paling lambat {days} hari sejak faktur tagihan terbit, sesuai tanggal jatuh tempo yang tercantum, dan hanya ke rekening resmi perusahaan yang tercantum dalam faktur tagihan ini. Kami tidak bertanggung jawab atas pembayaran yang dilakukan ke rekening lain."),
                format!("Pelanggan wajib mencantumkan nomor faktur tagihan serta nama pelanggan dan perusahaan pada berita transfer, slip transfer, atau cek. Bukti pembayaran dapat diunggah melalui portal atau dikirim ke {}.", head.finance_email()),
                "Biaya transfer antarbank menjadi tanggungan pelanggan. Faktur tagihan dinyatakan lunas setelah seluruh total tagihan kami terima; pembayaran sebagian tidak melunasi faktur tagihan.".into(),
                "Keterlambatan pembayaran atau ketidaksesuaian data pembayaran dapat mengakibatkan penangguhan layanan.".into(),
                "Keberatan atas isi faktur tagihan diajukan paling lambat 7 (tujuh) hari sejak faktur tagihan diterima. Apabila tidak ada keberatan dalam jangka waktu tersebut, faktur tagihan dianggap telah disetujui.".into(),
                "Kuitansi dan faktur pajak diterbitkan setelah pembayaran diterima, dikirim melalui email, dan tersedia di portal.".into(),
            ]
        } else {
            vec![
                format!("Payment is due no later than {days} days after the invoice is issued, on the due date shown, and only to the company's official account stated on this invoice. We are not liable for payments made to any other account."),
                format!("The customer must state the invoice number and the customer and company name in the transfer remarks, transfer slip or cheque. Proof of payment may be uploaded in the portal or sent to {}.", head.finance_email()),
                "Interbank transfer fees are borne by the customer. An invoice is settled only once we have received the full amount due; partial payment does not settle the invoice.".into(),
                "Late payment or mismatched payment data may result in suspension of the service.".into(),
                "Objections to the contents of this invoice must be raised within 7 (seven) days of receiving it. If no objection is raised within that period, the invoice is deemed accepted.".into(),
                "The receipt and tax invoice are issued after payment is received, sent by email and available in the portal.".into(),
            ]
        }
    } else {
        Vec::new()
    };
    let terms: Vec<String> = if ent || quo { terms } else { terms.iter().map(|x| personal_terms(x)).collect() };
    if !terms.is_empty() {
        if y - 14.0 < bottom {
            y = new_page!();
        }
        pen.color(NAVY);
        pen.text(&t("Terms & conditions"), 7.8, left, y, true);
        y -= 4.8;
        // S&K dua kolom kanan-kiri, rata kanan-kiri; boleh bersambung ke halaman berikutnya.
        let col_w = (right - left - 6.0) / 2.0;
        let wrapped: Vec<Vec<(String, bool)>> = terms.iter().map(|x| justified(x, 6.9, col_w - 6.0)).collect();
        let heights: Vec<f32> = wrapped.iter().map(|l| l.len() as f32 * 3.4 + 0.8).collect();
        let note = doc.notes.as_deref().filter(|n| !n.trim().is_empty()).map_or(0.0, |n| 7.6 + wrap_mm(n, 6.9, right - left).len().min(6) as f32 * 3.4);
        let mut from = 0;
        while from < wrapped.len() {
            let (left_end, end, last) = split_columns(&heights, from, y - bottom, note + 40.0);
            y = pen.term_columns(&wrapped, from, left_end, end, left, y, col_w, 6.9, 3.4);
            from = end;
            if !last && from < wrapped.len() {
                y = new_page!();
            }
        }
        y -= 3.0;
    }
    if let Some(n) = doc.notes.as_deref().filter(|n| !n.trim().is_empty()) {
        let ls: Vec<String> = wrap_mm(n, 6.9, right - left).into_iter().take(6).collect();
        if y - 6.0 - ls.len() as f32 * 3.4 < bottom {
            y = new_page!();
        }
        pen.color(NAVY);
        pen.text(&t("Notes"), 7.8, left, y, true);
        y -= 4.6;
        pen.color(INK);
        for l in &ls {
            pen.text(l, 6.9, left, y, false);
            y -= 3.4;
        }
        y -= 3.0;
    }

    // ── Signatures (block 58 mm; signature space 18 mm, line, "Name, Role")
    let block_h = 36.0;
    if y - block_h < bottom {
        y = new_page!();
    }
    let sw = 58.0;
    let sign = |pen: &Pen, x0: f32, y0: f32, caption: &str, org: &str, name: &str, role: &str, image: Option<&crate::signature::SigImage>| {
        pen.color(NAVY);
        pen.text(caption, 7.6, x0, y0, true);
        pen.color(INK);
        pen.text(org, 7.6, x0, y0 - 4.1, false);
        if let Some(img) = image {
            pen.raw_rgb(img, x0, y0 - SIGN_LINE + 0.5, SIGN_IMG_H.min(SIGN_IMG_W * img.height as f32 / img.width as f32));
        }
        pen.line(x0, y0 - SIGN_LINE, x0 + sw, y0 - SIGN_LINE, 0.25, 0.4);
        if !name.is_empty() {
            pen.text(name, 7.3, x0, y0 - SIGN_LINE - 4.0, true);
            if !role.is_empty() {
                pen.color(INK);
                pen.text(&format!(", {role}"), 7.3, x0 + width_mm(name, 7.3, true), y0 - SIGN_LINE - 4.0, false);
            }
        }
    };
    let (sname, srole, simg) = x.signer.as_ref().map(|(n, r, i)| (n.clone(), r.clone(), i.as_ref())).unwrap_or_default();
    if quo {
        let (org, name) = match x.brand.as_deref() {
            Some(brand) => (brand, doc.accepted_name.as_deref().unwrap_or(&doc.customer_name)),
            None => (doc.customer_name.as_str(), doc.accepted_name.as_deref().unwrap_or("")),
        };
        sign(&pen, right - sw, y, &t("Approved by,"), org, name, "", None);
        let seller = if split && !ent { line_name(doc.service_line.as_deref()).to_string() } else { head.seller_name(ent) };
        sign(&pen, left, y, &t("Sincerely,"), &seller, &sname, &srole, simg);
    } else {
        let payment = head.payment_lines(ent);
        if !payment.is_empty() {
            pen.color(NAVY);
            pen.text(&t("Payment account"), 7.6, left, y, true);
            pen.color(INK);
            let mut py = y - 4.1;
            for l in payment.iter().flat_map(|l| wrap_mm(l, 7.4, 90.0)).take(6) {
                pen.text(&l, 7.4, left, py, false);
                py -= 3.9;
            }
            if ent && !head.npwp.is_empty() {
                pen.text(&format!("NPWP {}", head.npwp), 7.4, left, py, false);
            }
        }
        if paid && (calc::receipt_needs_stamp(ent, paid, doc.total) || doc.stamp_duty > 0) {
            let (bx, by) = (right - sw, y - SIGN_LINE + 1.6);
            pen.layer.set_outline_color(Color::Rgb(Rgb::new(0.7, 0.72, 0.8, None)));
            pen.layer.set_outline_thickness(0.4);
            pen.layer.set_line_dash_pattern(printpdf::LineDashPattern { dash_1: Some(2), gap_1: Some(1), ..Default::default() });
            pen.layer.add_rect(Rect::new(Mm(bx), Mm(by), Mm(bx + 24.0), Mm(by + 15.0)).with_mode(PaintMode::Stroke));
            pen.layer.set_line_dash_pattern(printpdf::LineDashPattern::default());
            pen.color(MUTED);
            pen.text(&t("Stamp"), 6.0, bx + 7.5, by + 8.6, false);
            pen.text(&t("duty"), 6.0, bx + 8.5, by + 5.4, false);
        }
        sign(&pen, right - sw, y, &t("Sincerely,"), &head.seller_name(ent), &sname, &srole, simg);
    }

    // ── Every page: letterhead, title, number, date, page x of y, footer.
    let n = layers.len();
    let email = if paid { head.finance_email().to_string() } else { head.letterhead_email(&doc.doc_type).to_string() };
    for (i, layer) in layers.iter().enumerate() {
        let p = Pen { layer: layer.clone(), regular: &regular, bold: &bold, italic: &italic };
        draw_letterhead(&p, head, doc.service_line.as_deref(), &email, right);
        p.color(NAVY);
        p.right(&label, 13.5, right, 263.0, true);
        p.color(MUTED);
        p.right(&format!("No. {number}"), 6.9, right, 258.2, false);
        let date = if n > 1 { format!("{} {}, {} {} {} {}", t("Date"), fmt(doc.issue_date), t("Page"), i + 1, t("of"), n) } else { format!("{} {}", t("Date"), fmt(doc.issue_date)) };
        p.right(&date, 6.9, right, 253.9, false);
        draw_footer(&p, head);
    }
    pdf.save_to_bytes()
}

/// Letterhead footer as on the company KOP: offices in columns with navy separators, swoosh bottom right.
fn draw_footer(pen: &Pen, head: &Letterhead) {
    draw_footer_opts(pen, head, false);
}

/// Footer 3 kantor; `paraf` = kotak paraf Pihak I | Pihak II di kanan tanpa ornamen (MSA).
fn draw_footer_opts(pen: &Pen, head: &Letterhead, paraf: bool) {
    if paraf {
        let (w, h, x, y) = (18.0_f32, 14.0_f32, 191.0_f32 - 36.0, 9.0_f32);
        pen.frame(x, y, w * 2.0, h, 0.62);
        pen.line(x + w, y, x + w, y + h, 0.62, 0.3);
        pen.color(MUTED);
        for (i, l) in ["Paraf Pihak I", "Paraf Pihak II"].iter().enumerate() {
            let tx = x + w * i as f32 + (w - width_mm(l, 5.6, false)) / 2.0;
            pen.text(l, 5.6, tx, y + h - 3.2, false);
        }
    } else {
        // Kanvas: lebar 234 px, menjorok 25 px di bawah halaman.
        pen.jpeg(SWOOSH, 878, 624, 148.1, -6.6, 44.0);
    }
    let (x0, col) = (18.0_f32, 46.0_f32);
    for (i, o) in head.offices.iter().take(3).enumerate() {
        let x = x0 + col * i as f32;
        if i > 0 {
            pen.layer.set_outline_color(Color::Rgb(Rgb::new(NAVY.0, NAVY.1, NAVY.2, None)));
            pen.layer.set_outline_thickness(0.5);
            pen.layer.add_line(Line { points: vec![(Point::new(Mm(x - 2.6), Mm(21.4)), false), (Point::new(Mm(x - 2.6), Mm(7.3)), false)], is_closed: false });
        }
        pen.color(NAVY);
        pen.text(&o.label, 7.0, x, 18.6, true);
        pen.color(MUTED);
        let rows: Vec<String> = o.address.lines().flat_map(|l| wrap_mm(l, 6.6, 42.0)).collect();
        for (j, l) in rows.iter().take(4).enumerate() {
            pen.text(l, 6.6, x, 15.1 - j as f32 * 3.45, false);
        }
    }
}

/// Header as on the company KOP: logo (per service line) left, contacts with icons right.
fn draw_letterhead(pen: &Pen, head: &Letterhead, line: Option<&str>, email: &str, right: f32) {
    pen.logo(line, 18.0, 288.5, 16.4);
    for (i, (icon, txt)) in [(ICON_PHONE, format!("Telp. {}", head.phone)), (ICON_MAIL, email.to_string()), (ICON_WEB, head.website.clone())].iter().enumerate() {
        let ty = 282.4 - i as f32 * 4.5;
        pen.jpeg(icon, 136, 136, right - 3.4, ty - 0.95, 3.4);
        pen.color(NAVY);
        pen.right(txt, 7.6, right - 5.0, ty, false);
    }
}

// ───────────── Form documents (FAB, BA, SPK, BAA, BAST, PKS) ─────────────

/// A form-style document: key/value sections, an optional item table, terms and signature blocks.
#[derive(Default)]
pub struct FormDoc {
    /// Dokumen kontrak: Indonesia + Inggris dalam satu file.
    pub bilingual: bool,
    pub title: String,
    pub number: String,
    pub line: Option<String>,
    /// Letterhead email (defaults to the billing address).
    pub email: Option<String>,
    pub issue_date: chrono::NaiveDate,
    /// Baris status di bawah tanggal (Work Order).
    pub status: Option<String>,
    pub sections: Vec<(String, Vec<(String, String)>)>,
    /// (line kind, description, quantity, unit price, amount)
    pub items: Vec<(String, String, String, i64, i64)>,
    /// (label, amount, emphasised)
    pub totals: Vec<(String, i64, bool)>,
    pub terms: Vec<String>,
    pub signers: Vec<Signer>,
    /// Blok "Kepada" (kanvas): nama PT tebal + baris alamat/NPWP.
    pub to: Option<(String, Vec<String>)>,
    /// Nama PIC di atas nama PT pada blok "Kepada".
    pub to_lead: Option<String>,
    /// Tabel dan ketentuan Pesanan Pembelian (kanvas p-po).
    pub po: Option<PoSheet>,
    /// Fakta di kanan blok Kepada (Lini Layanan, Jadwal, …).
    pub facts: Vec<(String, String)>,
    /// Paragraf pembuka di bawah blok Kepada.
    pub intro: Option<String>,
    /// Tabel bebas (perangkat + SN, hasil tes, pekerjaan).
    pub tables: Vec<FormTable>,
    /// Checklist pekerjaan (kotak centang).
    pub checklist: Vec<String>,
    /// Kotak "Jam Mulai / Jam Selesai" (SPK).
    pub times: bool,
    /// Bagian berupa bilah navy bernomor dengan isi dua kolom (Formulir Berlangganan).
    pub bars: bool,
    /// Jam mulai / selesai yang sudah tercatat (kosong = garis isian).
    pub time_values: (Option<String>, Option<String>),
    /// Judul daftar poin (bawaan "Syarat & Ketentuan").
    pub terms_title: Option<String>,
    /// Pasal-pasal (MSA): (judul, isi).
    pub articles: Vec<(String, String)>,
    /// Kalimat penutup sebelum tanda tangan.
    pub closing: Option<String>,
    /// Kotak paraf Pihak I | Pihak II di kanan footer, tanpa ornamen (MSA).
    pub paraf: bool,
    /// Formulir Berlangganan (kanvas p-sof*): kotak Ringkasan Pesanan (sel, baris referensi).
    pub summary: Option<(Vec<(String, String)>, (String, String))>,
    /// Formulir Berlangganan: isi bernomor (bilah navy, isian dua kolom, biaya, simulasi tagihan…).
    pub blocks: Vec<SofBlock>,
    /// Anak judul (nama Inggris) di bawah judul, SAC/SHC.
    pub subtitle: Option<String>,
    /// Link verifikasi yang dicetak sebagai QR di antara kedua tanda tangan (WO Colocation).
    pub qr: Option<String>,
}

pub struct PoSheet {
    /// (deskripsi, keterangan jenis, jumlah, harga satuan, PPN, total)
    pub rows: Vec<(String, String, String, i64, i64, i64)>,
    pub total: i64,
}

/// Blok isi Formulir Berlangganan (kanvas p-sof, p-sofn, p-sofnt, p-sofm).
/// Nilai penanda: baris `Cols` ini subjudul tebal tanpa nilai.
pub const SUBHEAD: &str = "\u{1}";

pub enum SofBlock {
    /// Bilah navy: judul bernomor + keterangan kecil.
    Bar(String, Option<String>),
    /// Isian label–nilai dua kolom.
    Kv(Vec<(String, String)>),
    /// Isian label–nilai satu kolom lebar.
    Wide(Vec<(String, String)>),
    /// Subjudul navy tebal + keterangan abu.
    Sub(String, Option<String>),
    /// Dua subjudul berdampingan (kolom kiri dan kanan).
    Sub2(String, String),
    /// Daftar kotak centang (label, ada).
    Checks(Vec<(String, bool)>),
    /// Daftar periksa dua kolom, dibaca ke bawah.
    CheckCols(Vec<(String, bool)>),
    /// Rincian biaya per layanan: nama + harga tebal, "SKU, qty × harga", lalu "Rincian:" berpoin.
    Items(Vec<SofItem>),
    /// Dua kolom label–nilai yang berdiri sendiri, dengan garis tipis antar baris.
    Cols(Vec<(String, String)>, Vec<(String, String)>),
    /// Dua kotak simulasi tagihan berdampingan.
    Boxes(Vec<BillBox>),
    /// Langkah penagihan bernomor (judul, isi).
    Steps(Vec<(String, String)>),
    /// Paragraf kecil; awalan sebelum ':' ditebalkan bila `true`.
    Note(String, bool),
    /// Tabel kotak bergaris, isi rata tengah, menempel di bawah bilahnya (Work Order).
    Grid(Grid),
    /// Tabel bebas.
    #[allow(dead_code)]
    Table(FormTable),
    /// Daftar bernomor.
    Numbered(Vec<String>),
    /// Kotak hijau hasil (SHC): judul besar + keterangan.
    Verdict(String, String),
    /// Foto bukti dua kolom (keterangan, gambar).
    Photos(Vec<(String, crate::signature::SigImage)>),
    /// Kotak tanda tangan di posisi ini; lampiran boleh mengikuti di halaman berikutnya.
    Signatures,
}

pub struct SofItem {
    pub name: String,
    pub meta: String,
    pub bullets: Vec<String>,
    pub amount: i64,
}

pub struct BillBox {
    pub title: String,
    pub hint: String,
    pub rows: Vec<(String, i64)>,
    pub total: i64,
}

pub struct Grid {
    /// Judul kelompok (teks, jumlah kolom); teks kosong = kepala kolom itu setinggi dua baris. Kosong semua = satu baris.
    pub groups: Vec<(String, usize)>,
    /// (judul kolom, lebar mm; 0 = sisa lebar)
    pub cols: Vec<(String, f32)>,
    pub rows: Vec<Vec<String>>,
}

pub struct FormTable {
    pub title: Option<String>,
    /// (judul kolom, lebar mm, rata kanan)
    pub cols: Vec<(String, f32, bool)>,
    pub rows: Vec<Vec<String>>,
}

pub struct Signer {
    pub caption: String,
    pub org: String,
    pub name: String,
    pub role: String,
    /// Draw a stamp-duty (meterai) box in the signature space.
    pub stamp: bool,
    /// Text under the signature space instead of a name (e.g. "approved in the portal").
    pub note: Option<String>,
    /// Signature template of the approver, printed once the document is approved.
    pub image: Option<crate::signature::SigImage>,
}

/// QR verifikasi teknisi, terpusat di `cx` dengan sisi atas di `top`, berikut domain resminya.
fn draw_qr(pen: &Pen, url: &str, cx: f32, top: f32, lang: &str) {
    const SIDE: f32 = 23.0;
    let Ok(code) = qrcode::QrCode::new(url.as_bytes()) else { return };
    let n = code.width();
    let m = SIDE / n as f32;
    for (i, c) in code.to_colors().into_iter().enumerate() {
        if c == qrcode::Color::Dark {
            pen.fill(cx - SIDE / 2.0 + (i % n) as f32 * m, top - (i / n + 1) as f32 * m, m, m, (0.0, 0.0, 0.0));
        }
    }
    let host = url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or_default();
    let lines = [(i18n::tr_in(lang, "Scan to verify the technician"), true), (format!("{}: {host}", i18n::tr_in(lang, "Official domain")), false)];
    for (i, (t, bold)) in lines.iter().enumerate() {
        pen.color(if *bold { NAVY } else { MUTED });
        pen.text(t, 6.4, cx - width_mm(&ascii(t), 6.4, *bold) / 2.0, top - SIDE - 3.4 - i as f32 * 3.0, *bold);
    }
}

/// Blok tanda tangan (maksimal tiga pihak) dengan garis atas di `sy`.
/// Ukuran tanda tangan, sama di semua dokumen (mm): jarak garis dari keterangan dan batas gambar.
/// Garis 25 mm di bawah keterangan: cukup untuk meterai tempel.
const SIGN_LINE: f32 = 25.0;
const SIGN_IMG_W: f32 = 46.0;
const SIGN_IMG_H: f32 = 15.0;

fn draw_signers(pen: &Pen, doc: &FormDoc, sy: f32, _columns: bool, lang: &str) {
    let two = doc.bilingual;
    let (left, right) = (18.0_f32, 191.0_f32);
        if let Some(url) = &doc.qr {
            draw_qr(pen, url, (left + right) / 2.0, sy + 1.0, lang);
        }
        let n = doc.signers.len().min(3) as f32;
        let col = (right - left) / n;
        for (i, s) in doc.signers.iter().take(3).enumerate() {
            // First signer left-aligned, last right-aligned, a middle one centred.
            let (anchor, align) = match (i, doc.signers.len()) {
                (0, _) => (left, 0),
                (i, n) if i + 1 == n => (right, 2),
                _ => (left + col * i as f32 + col / 2.0, 1),
            };
            let put = |txt: &str, size: f32, yy: f32, b: bool| match align {
                0 => pen.text(txt, size, anchor, yy, b),
                2 => pen.right(txt, size, anchor, yy, b),
                _ => pen.text(txt, size, anchor - width_mm(&ascii(txt), size, b) / 2.0, yy, b),
            };
            pen.color(NAVY);
            put(&s.caption, 7.6, sy, true);
            pen.color(INK);
            put(&s.org, 7.6, sy - 4.1, false);
            if s.stamp {
                // Meterai tempel di ujung kiri garis tanda tangan pihak itu, supaya tanda tangan mengenainya.
                let half = if doc.signers.len() > 2 { 25.0 } else { 29.0 };
                let bx = match align { 0 => anchor, 2 => anchor - half * 2.0, _ => anchor - half };
                pen.frame(bx, sy - 23.4, 24.0, 15.0, 0.62);
                pen.color(MUTED);
                // Dua bahasa ditumpuk supaya muat di dalam kotak.
                let mut lines: Vec<String> = if two { vec![i18n::tr_in("id", "Stamp duty"), "Stamp duty".to_string()] } else { vec![i18n::tr_in(lang, "Stamp duty")] };
                lines.push(format_idr(calc::STAMP_DUTY));
                let top = sy - 15.9 + (lines.len() as f32 - 1.0) * 1.5;
                for (j, l) in lines.iter().enumerate() {
                    pen.text(l, 6.4, bx + 12.0 - width_mm(&ascii(l), 6.4, false) / 2.0, top - j as f32 * 3.0, false);
                }
            }
            if let Some(img) = &s.image {
                let h = SIGN_IMG_H.min(SIGN_IMG_W * img.height as f32 / img.width as f32);
                let w = h * img.width as f32 / img.height as f32;
                let x = match align { 0 => anchor, 2 => anchor - w, _ => anchor - w / 2.0 };
                pen.raw_rgb(img, x, sy - SIGN_LINE + 0.5, h);
            }
            match &s.note {
                Some(note) => {
                    let lines = runs(note, 6.6, 54.0);
                    let bh = lines.len() as f32 * 3.2 + 4.0;
                    let bx = match align { 0 => anchor, 2 => anchor - 58.0, _ => anchor - 29.0 };
                    pen.layer.set_outline_color(Color::Rgb(Rgb::new(0.38, 0.72, 0.55, None)));
                    pen.layer.set_outline_thickness(0.4);
                    pen.layer.set_line_dash_pattern(printpdf::LineDashPattern { dash_1: Some(2), gap_1: Some(1), ..Default::default() });
                    pen.layer.add_rect(Rect::new(Mm(bx), Mm(sy - 10.0 - bh), Mm(bx + 58.0), Mm(sy - 10.0)).with_mode(PaintMode::Stroke));
                    pen.layer.set_line_dash_pattern(printpdf::LineDashPattern::default());
                    pen.runs(&lines, 6.6, bx + 2.0, sy - 13.6, 3.2, (0.07, 0.50, 0.36), false);
                    let ly = sy - (10.0 + bh + 1.5).max(SIGN_LINE);
                    pen.line(bx, ly, bx + 58.0, ly, 0.25, 0.4);
                    pen.color(INK);
                    if !s.name.is_empty() {
                        let role = if s.role.is_empty() { String::new() } else { format!(", {}", inline(&s.role)) };
                        pen.text(&s.name, 7.3, bx, ly - 4.0, true);
                        pen.text(&role, 7.3, bx + width_mm(&ascii(&s.name), 7.3, true), ly - 4.0, false);
                    }
                }
                None => {
                    // Kanvas: garis lalu "Nama, Jabatan" satu baris.
                    let half = if doc.signers.len() > 2 { 25.0 } else { 29.0 };
                    let (lx0, lx1) = match align { 0 => (anchor, anchor + half * 2.0), 2 => (anchor - half * 2.0, anchor), _ => (anchor - half, anchor + half) };
                    pen.line(lx0, sy - SIGN_LINE, lx1, sy - SIGN_LINE, 0.25, 0.4);
                    pen.color(INK);
                    if !s.name.is_empty() {
                        // "Nama, Jabatan": nama tebal (kanvas).
                        let role = if s.role.is_empty() { String::new() } else { format!(", {}", inline(&s.role)) };
                        let w = width_mm(&ascii(&s.name), 7.3, true) + width_mm(&ascii(&role), 7.3, false);
                        let x0 = match align { 0 => anchor, 2 => anchor - w, _ => anchor - w / 2.0 };
                        pen.text(&s.name, 7.3, x0, sy - SIGN_LINE - 4.0, true);
                        pen.text(&role, 7.3, x0 + width_mm(&ascii(&s.name), 7.3, true), sy - SIGN_LINE - 4.0, false);
                    }
                }
            }
        }
}

pub fn render_form(doc: &FormDoc, head: &Letterhead, lang: &str) -> Result<Vec<u8>, printpdf::Error> {
    let two = doc.bilingual;
    let t = |s: &str| if two { bi(&i18n::tr_in("id", s), s) } else { i18n::tr_in(lang, s) };
    let words_of = |n: i64| if two { bi(&terbilang(n), &words_en(n)) } else { in_words(lang, n) };
    // MSA: pasal dan paragraf kanan–kiri. Dokumen lain: Inggris di bawah Indonesia.
    let columns = two && doc.paraf;
    // Hanya MSA yang dua bahasa (kiri Inggris, kanan Indonesia); dokumen lain mengikuti bahasa akun.
    set_pdf_lang(if columns { None } else { Some(lang) });
    let fmt = |d: chrono::NaiveDate| {
        let date = |m: String| format!("{:02} {} {}", chrono::Datelike::day(&d), m, chrono::Datelike::year(&d));
        let en = MONTHS[chrono::Datelike::month0(&d) as usize];
        if two { bi(&date(i18n::tr_in("id", en)), &date(en.to_string())) } else { date(i18n::tr_in(lang, en)) }
    };
    let (pdf, p1, l1) = PdfDocument::new(doc.number.clone(), Mm(210.0), Mm(297.0), "page");
    let regular = pdf.add_builtin_font(BuiltinFont::Helvetica)?;
    let bold = pdf.add_builtin_font(BuiltinFont::HelveticaBold)?;
    let italic = pdf.add_builtin_font(BuiltinFont::HelveticaOblique)?;
    let mut pen = Pen { layer: pdf.get_page(p1).get_layer(l1), regular: &regular, bold: &bold, italic: &italic };
    let mut pages = vec![(p1, l1)];
    let (left, right) = (18.0_f32, 191.0_f32);
    // Batas isi (kanvas): 28 px di atas footer.
    let bottom = 33.0_f32;
    let mut y = 246.0_f32;
    // New page when the next block would run into the footer.
    macro_rules! room {
        ($need:expr) => {
            if y - $need < bottom {
                let (p, l) = pdf.add_page(Mm(210.0), Mm(297.0), "page");
                pages.push((p, l));
                pen = Pen { layer: pdf.get_page(p).get_layer(l), regular: &regular, bold: &bold, italic: &italic };
                y = 246.0;
            }
        };
    }
    // Paragraf selebar halaman; `columns` = Indonesia di kiri, Inggris di kanan.
    macro_rules! para {
        ($text:expr, $size:expr, $step:expr) => {{
            let (size, step) = ($size, $step);
            if columns {
                let half = (right - left) / 2.0;
                let (a, b) = split_langs($text);
                let (a, b) = (justified(&a, size, half - 4.0), justified(&b, size, half - 4.0));
                for i in 0..a.len().max(b.len()) {
                    room!(step + 0.4);
                    for (col, x) in [(&b, left), (&a, left + half + 4.0)] {
                        if let Some((l, stretch)) = col.get(i) {
                            pen.color(INK);
                            pen.stretched(l, *stretch, size, x, y, half - 4.0);
                        }
                    }
                    y -= step;
                }
            } else {
                for line in runs($text, size, right - left) {
                    room!(step + 0.4);
                    pen.runs(std::slice::from_ref(&line), size, left, y, step, INK, false);
                    y -= step;
                }
            }
        }};
    }
    // ── Kepada (kiri) + fakta dokumen (kanan)
    if let Some((name, lines)) = &doc.to {
        pen.color(NAVY);
        pen.text(&t("To"), 7.6, left, y, true);
        pen.color(INK);
        let mut top = y - 4.4;
        if let Some(lead) = &doc.to_lead {
            pen.text(lead, 7.6, left, top, false);
            top -= 4.1;
        }
        pen.text(name, 7.6, left, top, true);
        let mut by = top - 4.1;
        for l in lines.iter().flat_map(|l| wrap_mm(l, 7.6, 100.0)).take(6) {
            pen.text(&l, 7.6, left, by, false);
            by -= 4.1;
        }
        let mut fy = y;
        for (k, v) in &doc.facts {
            pen.color(NAVY);
            pen.right(k, 7.6, right, fy, true);
            pen.color(INK);
            pen.right(v, 7.6, right, fy - 4.1, false);
            fy -= 9.6;
        }
        y = by.min(fy + 5.5) - 4.0;
    }
    if let Some(intro) = &doc.intro {
        para!(intro, 7.6, 4.0);
        y -= 3.0;
    }

    // ── Formulir Berlangganan (kanvas): Ringkasan Pesanan + blok bernomor.
    if let Some((cells, (rk, rv))) = &doc.summary {
        let cw = (right - left) / cells.len().max(1) as f32;
        let values: Vec<Vec<(String, bool)>> = cells.iter().map(|(_, v)| runs(v, 7.0, cw - 4.0)).collect();
        let vn = values.iter().map(|v| v.len()).max().unwrap_or(1) as f32;
        let refs = runs(rv, 7.0, right - left - 4.0);
        let split = 7.4 + (vn - 1.0) * 3.2 + 2.0;
        let h = if rk.is_empty() { split + 2.0 } else { split + 6.0 + refs.len() as f32 * 3.2 + 1.5 };
        pen.frame(left, y - h + 2.0, right - left, h, 0.80);
        for (i, ((k, _), v)) in cells.iter().zip(values.iter()).enumerate() {
            let x = left + i as f32 * cw;
            if i > 0 {
                pen.line(x, y + 2.0, x, y - split, 0.86, 0.3);
            }
            pen.color(MUTED);
            pen.text(k, 6.2, x + 2.0, y - 2.4, false);
            pen.runs(v, 7.0, x + 2.0, y - 6.6, 3.2, INK, false);
        }
        if !rk.is_empty() {
            pen.line(left, y - split, right, y - split, 0.86, 0.3);
            pen.color(MUTED);
            pen.text(rk, 6.2, left + 2.0, y - split - 2.8, false);
            pen.runs(&refs, 7.0, left + 2.0, y - split - 6.0, 3.2, INK, false);
        }
        y -= h + 4.0;
    }
    let money = |v: i64| format_idr(v);
    let sign_below = !doc.signers.is_empty();
    let last_bar = doc.blocks.iter().rposition(|b| matches!(b, SofBlock::Bar(..)));
    for (index, b) in doc.blocks.iter().enumerate() {
        // Tanda tangan tidak boleh sendirian di halaman baru: bagian teks terakhir ikut pindah bersamanya.
        if sign_below && Some(index) == last_bar {
            let tail: Option<f32> = doc.blocks[index + 1..].iter().try_fold(0.0, |sum, b| match b {
                SofBlock::Note(text, _) => Some(sum + runs(text, 7.0, right - left).len() as f32 * 3.6 + 3.0),
                SofBlock::Verdict(..) => Some(sum + 18.0),
                SofBlock::Signatures => Some(sum),
                _ => None,
            });
            if let Some(tail) = tail {
                room!(7.6 + tail + 54.0);
            }
        }
        match b {
            // Bilah tepat di atas tabel menyatu dengan kepala tabelnya (tidak ada tabel dobel).
            SofBlock::Bar(..) if matches!(doc.blocks.get(index + 1), Some(SofBlock::Table(t)) if t.title.is_none()) => {}
            SofBlock::Bar(title, hint) => {
                // Judul tidak boleh tertinggal di bawah halaman tanpa isinya.
                let next = match doc.blocks.get(index + 1) {
                    Some(SofBlock::Sub(..)) => 9.0 + first_height(doc.blocks.get(index + 2)),
                    b => first_height(b),
                };
                room!(9.0 + next);
                pen.fill(left, y - 2.0, right - left, 5.8, NAVY);
                pen.color((1.0, 1.0, 1.0));
                pen.text(title, 7.0, left + 2.0, y, true);
                let mut below = None;
                if let Some(h) = hint {
                    let x = left + 3.5 + width_mm(&ascii(title), 7.0, true);
                    if x + width_mm(&ascii(h), 6.4, false) <= right {
                        pen.text(h, 6.4, x, y, false);
                    } else {
                        below = Some(runs(h, 6.4, right - left));
                    }
                }
                y -= 7.6;
                if let Some(lines) = below {
                    y += 2.2;
                    pen.runs(&lines, 6.4, left, y, 3.0, MUTED, false);
                    y -= lines.len() as f32 * 3.0 + 1.6;
                }
            }
            SofBlock::Sub(title, hint) => {
                // Subjudul ikut pindah bersama isi pertamanya.
                room!(9.0 + first_height(doc.blocks.get(index + 1)));
                y -= 1.0;
                pen.color(NAVY);
                pen.text(title, 7.2, left, y, true);
                let mut below = None;
                if let Some(h) = hint {
                    let x = left + 1.5 + width_mm(&ascii(title), 7.2, true);
                    let text = format!("- {h}");
                    if x + width_mm(&ascii(&text), 6.4, false) <= right {
                        pen.color(MUTED);
                        pen.layer.use_text(ascii(&text), 6.4, Mm(x), Mm(y), &italic);
                    } else {
                        below = Some(runs(h, 6.4, right - left));
                    }
                }
                y -= 4.6;
                if let Some(lines) = below {
                    y += 1.0;
                    pen.runs(&lines, 6.4, left, y, 3.0, MUTED, false);
                    y -= lines.len() as f32 * 3.0 + 1.4;
                }
            }
            SofBlock::Sub2(a, c) => {
                room!(9.0);
                y -= 1.0;
                pen.color(NAVY);
                pen.text(a, 7.2, left, y, true);
                pen.text(c, 7.2, left + (right - left) / 2.0, y, true);
                y -= 4.6;
            }
            SofBlock::Kv(rows) => {
                let half = (right - left) / 2.0;
                let (label_w, value_w) = (28.0_f32, half - 31.0);
                for pair in rows.chunks(2) {
                    let wrapped: Vec<_> = pair.iter().map(|(k, v)| (runs(k, 6.6, label_w - 1.0), runs(v, 6.9, value_w))).collect();
                    let h = wrapped.iter().map(|(k, v)| if k.iter().all(|l| l.0.is_empty()) { v.len() } else { k.len().max(v.len()) }).max().unwrap_or(1) as f32 * 3.3 + 1.5;
                    room!(h);
                    for (col, (k, v)) in wrapped.iter().enumerate() {
                        let x = left + col as f32 * half;
                        pen.runs(k, 6.6, x, y, 3.3, MUTED, false);
                        pen.runs(v, 6.9, x + label_w, y, 3.3, INK, false);
                    }
                    y -= h;
                }
                y -= 1.5;
            }
            SofBlock::Wide(rows) => {
                let label_w = 28.0_f32;
                for (k, v) in rows {
                    let (kl, vl) = (runs(k, 6.6, label_w - 1.0), runs(v, 6.9, right - left - label_w));
                    let h = kl.len().max(vl.len()) as f32 * 3.3 + 1.5;
                    room!(h);
                    pen.runs(&kl, 6.6, left, y, 3.3, MUTED, false);
                    pen.runs(&vl, 6.9, left + label_w, y, 3.3, INK, false);
                    y -= h;
                }
                y -= 1.5;
            }
            SofBlock::Checks(items) => {
                room!(6.0);
                let mut x = left;
                for (label, ok) in items {
                    let w = width_mm(&ascii(label), 6.8, false) + 7.0;
                    if x + w > right {
                        x = left;
                        y -= 4.4;
                        room!(5.0);
                    }
                    pen.frame(x, y - 0.5, 2.6, 2.6, 0.45);
                    if *ok {
                        pen.line(x + 0.5, y + 0.9, x + 1.1, y + 0.1, 0.06, 0.45);
                        pen.line(x + 1.1, y + 0.1, x + 2.2, y + 1.8, 0.06, 0.45);
                    }
                    pen.color(INK);
                    pen.text(label, 6.8, x + 3.8, y, false);
                    x += w;
                }
                y -= 6.0;
            }
            SofBlock::CheckCols(items) => {
                let half = (right - left - 6.0) / 2.0;
                let rows = items.len().div_ceil(2);
                room!(rows as f32 * 5.0);
                for (i, (label, ok)) in items.iter().enumerate() {
                    let (x, ry) = (left + (i / rows) as f32 * (half + 6.0), y - (i % rows) as f32 * 5.0);
                    pen.frame(x, ry - 0.5, 2.6, 2.6, 0.45);
                    if *ok {
                        pen.line(x + 0.5, ry + 0.9, x + 1.1, ry + 0.1, 0.06, 0.45);
                        pen.line(x + 1.1, ry + 0.1, x + 2.2, ry + 1.8, 0.06, 0.45);
                    }
                    pen.color(INK);
                    pen.text(label, 6.8, x + 4.6, ry, false);
                    if i % rows + 1 < rows && i + 1 < items.len() {
                        pen.line(x, ry - 2.5, x + half, ry - 2.5, 0.90, 0.3);
                    }
                }
                y -= rows as f32 * 5.0 + 1.8;
            }
            SofBlock::Items(rows) => {
                for (i, it) in rows.iter().enumerate() {
                    let bullets: Vec<Vec<String>> = it.bullets.iter().map(|x| wrap_mm(x, 6.8, right - left - 8.0)).collect();
                    let n: usize = bullets.iter().map(|b| b.len()).sum();
                    let h = 7.0 + if n > 0 { 3.4 + n as f32 * 3.2 } else { 0.0 } + 1.8;
                    room!(h);
                    pen.color(INK);
                    pen.text(&it.name, 7.2, left, y, true);
                    pen.right(&money(it.amount), 7.2, right, y, true);
                    pen.color(MUTED);
                    pen.text(&it.meta, 6.8, left, y - 3.4, false);
                    let mut by = y - 6.8;
                    if n > 0 {
                        pen.color(INK);
                        pen.text(&split_langs(&bi("Rincian:", "Details:")).0, 6.8, left, by, true);
                        by -= 3.3;
                        for lines in &bullets {
                            pen.color(INK);
                            pen.text("\u{2022}", 6.8, left + 1.0, by, false);
                            for l in lines {
                                pen.color(INK);
                                pen.text(l, 6.8, left + 4.0, by, false);
                                by -= 3.2;
                            }
                        }
                    }
                    y -= h;
                    if i + 1 < rows.len() {
                        pen.line(left, y + 2.4, right, y + 2.4, 0.88, 0.3);
                    }
                }
                y -= 1.5;
            }
            SofBlock::Grid(g) => {
                const GRAY: f32 = 0.84;
                let fixed: f32 = g.cols.iter().map(|c| c.1).sum();
                let flex = (right - left - fixed).max(16.0);
                let mut xs = Vec::new();
                let mut x = left;
                for c in &g.cols {
                    let w = if c.1 == 0.0 { flex } else { c.1 };
                    xs.push((x, w));
                    x += w;
                }
                let center = |pen: &Pen, s: &str, size: f32, x: f32, w: f32, y: f32, bold: bool| pen.text(s, size, x + ((w - width_mm(&ascii(s), size, bold)) / 2.0).max(0.8), y, bold);
                let cell = |pen: &Pen, x: f32, w: f32, top: f32, h: f32, lines: &[String], head: bool| {
                    if head {
                        pen.fill(x, top - h, w, h, (0.93, 0.94, 0.96));
                    }
                    pen.frame(x, top - h, w, h, GRAY);
                    pen.color(if head { NAVY } else { INK });
                    let first = top - h / 2.0 - 0.8 + (lines.len() as f32 - 1.0) * 1.5;
                    for (j, l) in lines.iter().enumerate() {
                        center(pen, l, 6.3, x, w, first - j as f32 * 3.0, head);
                    }
                };
                // Bagian atas tabel menempel pada bilah judulnya; setelah isian teks diberi jarak.
                let under_bar = index.checked_sub(1).is_some_and(|i| matches!(doc.blocks[i], SofBlock::Bar(..)));
                let mut top = if under_bar { y + 5.6 } else { y + 3.6 };
                let two = !g.groups.is_empty();
                let head = |pen: &Pen, top: f32| -> f32 {
                    let mut i = 0;
                    for (title, span) in &g.groups {
                        let Some(&(x0, _)) = xs.get(i) else { break };
                        let w: f32 = xs[i..(i + span).min(xs.len())].iter().map(|c| c.1).sum();
                        if title.is_empty() {
                            cell(pen, x0, w, top, 10.0, &[g.cols[i].0.clone()], true);
                        } else {
                            cell(pen, x0, w, top, 5.0, std::slice::from_ref(title), true);
                            for k in i..(i + span).min(xs.len()) {
                                cell(pen, xs[k].0, xs[k].1, top - 5.0, 5.0, &[g.cols[k].0.clone()], true);
                            }
                        }
                        i += span;
                    }
                    if !two {
                        for (k, &(x0, w)) in xs.iter().enumerate() {
                            cell(pen, x0, w, top, 5.0, &[g.cols[k].0.clone()], true);
                        }
                    }
                    top - if two { 10.0 } else { 5.0 }
                };
                room!(16.0);
                top = top.min(y + 5.6);
                top = head(&pen, top);
                for row in &g.rows {
                    let cells: Vec<Vec<String>> = row.iter().enumerate().map(|(i, v)| (if v.is_empty() { "-" } else { v }).split('\n').flat_map(|l| wrap_mm(l, 6.3, xs.get(i).map(|c| c.1 - 1.6).unwrap_or(20.0))).collect::<Vec<_>>()).collect();
                    let h = 1.35 + 3.0 * cells.iter().map(|c| c.len()).max().unwrap_or(1) as f32;
                    if top - h < bottom {
                        y = -1.0;
                        room!(16.0);
                        top = head(&pen, y + 5.6);
                    }
                    for (i, lines) in cells.iter().enumerate() {
                        let Some(&(x0, w)) = xs.get(i) else { continue };
                        cell(&pen, x0, w, top, h, lines, false);
                    }
                    top -= h;
                }
                y = top - 5.6;
            }
            SofBlock::Cols(a, c) => {
                let half = (right - left - 6.0) / 2.0;
                let label_w = 27.0_f32;
                let wrap = |rows: &[(String, String)]| -> Vec<(Vec<(String, bool)>, Vec<(String, bool)>, f32, bool)> {
                    rows.iter()
                        .map(|(k, v)| {
                            let head = v == SUBHEAD;
                            let (k, v) = (runs(k, 6.8, if head { half } else { label_w - 1.0 }), runs(if head { "" } else { v }, 6.8, half - label_w));
                            let h = k.len().max(v.len()).max(1) as f32 * 3.2 + 1.8;
                            (k, v, h, head)
                        })
                        .collect()
                };
                let cols = [wrap(a), wrap(c)];
                let total = cols.iter().map(|c| c.iter().map(|r| r.2).sum::<f32>()).fold(0.0_f32, f32::max);
                room!(total);
                for (col, rows) in cols.iter().enumerate() {
                    let x = left + col as f32 * (half + 6.0);
                    let mut ry = y;
                    for (i, (k, v, h, head)) in rows.iter().enumerate() {
                        pen.runs(k, 6.8, x, ry, 3.2, if *head { INK } else { MUTED }, *head);
                        pen.runs(v, 6.8, x + label_w, ry, 3.2, INK, false);
                        ry -= h;
                        // Garis tipis hanya di antara dua isian, tidak di sekitar subjudul atau baris kosong.
                        let pair = |r: &(Vec<(String, bool)>, Vec<(String, bool)>, f32, bool)| !r.3 && r.0.iter().any(|(s, _)| !s.trim().is_empty());
                        if i + 1 < rows.len() && pair(&rows[i]) && pair(&rows[i + 1]) {
                            pen.line(x, ry + 2.5, x + half, ry + 2.5, 0.90, 0.3);
                        }
                    }
                }
                y -= total + 1.8;
            }
            SofBlock::Boxes(boxes) => {
                let gap = 5.0_f32;
                let n = boxes.len().max(1) as f32;
                let bw = (right - left - gap * (n - 1.0)) / n;
                let rows_max = boxes.iter().map(|b| b.rows.len()).max().unwrap_or(0) as f32;
                let heads: Vec<_> = boxes.iter().map(|b| (runs(&b.title, 7.2, bw - 6.0), runs(&b.hint, 6.2, bw - 6.0), runs(&format!("{}: {}", t("In words"), words_of(b.total)), 5.9, bw - 6.0))).collect();
                let tn = heads.iter().map(|h| h.0.len()).max().unwrap_or(1) as f32;
                let hn = heads.iter().map(|h| h.1.len()).max().unwrap_or(1) as f32;
                let wn = heads.iter().map(|h| h.2.len()).max().unwrap_or(1) as f32;
                let top_h = 2.4 + tn * 3.3 + 0.4 + hn * 2.8 + 2.4;
                let h = top_h + rows_max * 4.0 + 6.0 + wn * 2.8;
                room!(h + 2.0);
                for (i, (bx, (title, hint, words))) in boxes.iter().zip(heads.iter()).enumerate() {
                    let x = left + i as f32 * (bw + gap);
                    pen.frame(x, y - h + 2.0, bw, h, 0.82);
                    pen.runs(title, 7.2, x + 3.0, y - 2.4, 3.3, NAVY, true);
                    pen.runs(hint, 6.2, x + 3.0, y - 2.8 - tn * 3.3, 2.8, MUTED, false);
                    let mut ry = y - top_h - 0.6;
                    for (k, v) in &bx.rows {
                        pen.color(INK);
                        pen.text(k, 6.7, x + 3.0, ry, false);
                        pen.right(&money(*v), 6.7, x + bw - 3.0, ry, false);
                        ry -= 4.0;
                    }
                    let ty = y - top_h - 0.6 - rows_max * 4.0;
                    pen.line(x + 3.0, ty + 2.6, x + bw - 3.0, ty + 2.6, 0.30, 0.4);
                    pen.color(INK);
                    pen.text(&t("Total"), 7.2, x + 3.0, ty - 0.6, true);
                    pen.right(&money(bx.total), 7.2, x + bw - 3.0, ty - 0.6, true);
                    pen.color(MUTED);
                    for (j, (l, _)) in words.iter().enumerate() {
                        pen.layer.use_text(ascii(l), 5.9, Mm(x + bw - 3.0 - width_mm(l, 5.9, false)), Mm(ty - 4.4 - j as f32 * 2.8), &italic);
                    }
                }
                y -= h + 4.0;
            }
            SofBlock::Steps(steps) => {
                let n = steps.len().max(1) as f32;
                let cw = (right - left) / n;
                let bodies: Vec<Vec<(String, bool)>> = steps.iter().map(|(_, b)| runs(b, 6.1, cw - 5.0)).collect();
                let titles: Vec<Vec<(String, bool)>> = steps.iter().map(|(t, _)| runs(t, 6.7, cw - 4.0)).collect();
                let tn = titles.iter().map(|t| t.len()).max().unwrap_or(1) as f32;
                let h = 6.0 + tn * 3.0 + bodies.iter().map(|b| b.len()).max().unwrap_or(1) as f32 * 2.9;
                room!(h);
                for (i, (title, body)) in titles.iter().zip(bodies.iter()).enumerate() {
                    let x = left + i as f32 * cw;
                    // Lingkaran navy bernomor (kanvas).
                    pen.color(NAVY);
                    let (cx, cy, r) = (x + 2.2, y + 0.6, 2.3_f32);
                    let pts: Vec<(Point, bool)> = (0..24).map(|k| {
                        let a = k as f32 / 24.0 * std::f32::consts::TAU;
                        (Point::new(Mm(cx + r * a.cos()), Mm(cy + r * a.sin())), false)
                    }).collect();
                    pen.layer.add_polygon(printpdf::Polygon { rings: vec![pts], mode: PaintMode::Fill, winding_order: printpdf::path::WindingOrder::NonZero });
                    pen.color((1.0, 1.0, 1.0));
                    let num = (i + 1).to_string();
                    pen.text(&num, 6.4, x + 2.2 - width_mm(&num, 6.4, true) / 2.0, y - 0.1, true);
                    if i + 1 < steps.len() {
                        pen.line(x + 5.4, y + 0.6, x + cw - 1.5, y + 0.6, 0.75, 0.4);
                    }
                    pen.runs(title, 6.7, x, y - 6.0, 3.0, INK, true);
                    pen.runs(body, 6.1, x, y - 6.0 - title.len() as f32 * 3.0, 2.9, MUTED, false);
                }
                y -= h + 1.0;
            }
            SofBlock::Note(text, lead) => {
                let (id, en) = split_langs(text);
                let both = if id == en { vec![(id, false)] } else { vec![(id, false), (en, true)] };
                for (part, ital) in both {
                    for (i, l) in wrap_mm(&part, 6.4, right - left).iter().enumerate() {
                        room!(3.4);
                        match l.split_once(':').filter(|_| i == 0 && *lead) {
                            Some((a, rest)) => {
                                pen.color(INK);
                                pen.text(&format!("{a}:"), 6.4, left, y, true);
                                pen.runs(&[(rest.to_string(), ital)], 6.4, left + width_mm(&format!("{a}:"), 6.4, true), y, 3.1, MUTED, false);
                            }
                            None => pen.runs(&[(l.clone(), ital)], 6.4, left, y, 3.1, MUTED, false),
                        }
                        y -= 3.1;
                    }
                    y -= 0.6;
                }
                y -= 1.9;
            }
            SofBlock::Numbered(points) => {
                let col_w = (right - left - 6.0) / 2.0;
                let wrapped: Vec<Vec<(String, bool)>> = points.iter().map(|p| justified(&split_langs(p).0, 6.8, col_w - 6.0)).collect();
                let heights: Vec<f32> = wrapped.iter().map(|l| l.len() as f32 * 3.2 + 0.8).collect();
                let reserve = if matches!(doc.blocks.get(index + 1), Some(SofBlock::Signatures)) { 38.0 } else { 0.0 };
                let mut from = 0;
                while from < wrapped.len() {
                    let (left_end, end, last) = split_columns(&heights, from, y - bottom, reserve);
                    y = pen.term_columns(&wrapped, from, left_end, end, left, y, col_w, 6.8, 3.2);
                    from = end;
                    if !last && from < wrapped.len() {
                        room!(1000.0);
                    }
                }
                y -= 2.0;
            }
            // Kotak hijau "✓ LULUS UJI COBA" + kalimat, tepat sebelum tanda tangan (tidak boleh terpisah halaman).
            SofBlock::Verdict(title, note) => {
                let green = (0.08_f32, 0.34, 0.17);
                let tw = width_mm(&ascii(title), 10.0, true) + 16.0;
                let lines = runs(note, 7.2, right - left - tw - 4.0);
                let h = (lines.len() as f32 * 3.4 + 6.0).max(13.0);
                room!(h + 4.0 + 54.0);
                let top = y + 2.0;
                pen.fill(left, top - h, right - left, h, (0.92, 0.96, 0.93));
                let cy = top - h / 2.0;
                pen.layer.set_outline_color(Color::Rgb(Rgb::new(green.0, green.1, green.2, None)));
                pen.layer.set_outline_thickness(1.6);
                pen.layer.add_line(Line { points: [(left + 4.0, cy), (left + 5.4, cy - 1.4), (left + 8.4, cy + 1.8)].iter().map(|(a, b)| (Point::new(Mm(*a), Mm(*b)), false)).collect(), is_closed: false });
                pen.color(green);
                pen.text(&ascii(title), 10.0, left + 11.0, cy - 1.2, true);
                pen.runs(&lines, 7.2, left + tw, cy + (lines.len() as f32 - 1.0) * 1.7 - 1.0, 3.4, INK, false);
                y -= h + 3.0;
            }
            SofBlock::Photos(photos) => {
                let w = (right - left - 4.0) / 2.0;
                for pair in photos.chunks(2) {
                    room!(38.0);
                    for (col, (label, img)) in pair.iter().enumerate() {
                        let x = left + col as f32 * (w + 4.0);
                        let h = 29.0_f32.min(w * img.height as f32 / img.width.max(1) as f32);
                        let iw = h * img.width as f32 / img.height.max(1) as f32;
                        pen.frame(x, y - 27.0, w, 30.0, 0.82);
                        pen.raw_rgb(img, x + (w - iw) / 2.0, y - 26.5 + (29.0 - h) / 2.0, h);
                        pen.color(MUTED);
                        if let Some(l) = wrap_mm(label, 6.4, w).first() {
                            pen.text(l, 6.4, x, y - 30.4, false);
                        }
                    }
                    y -= 36.0;
                }
            }
            SofBlock::Signatures => {
                room!(38.0);
                draw_signers(&pen, doc, y - 2.0, columns, lang);
                y -= 39.0;
            }
            SofBlock::Table(tb) => {
                let fixed: f32 = tb.cols.iter().map(|c| c.1).sum();
                let flex = (right - left - fixed).max(20.0);
                let mut xs = Vec::new();
                let mut x = left;
                for c in &tb.cols {
                    let w = if c.1 == 0.0 { flex } else { c.1 };
                    xs.push((x, x + w));
                    x += w;
                }
                room!(16.0);
                // `title` terisi = tabel ringkas: judul bagian tetap di bilahnya sendiri, baris lebih rapat (Work Order).
                let compact = tb.title.is_some();
                if compact {
                    pen.fill(left, y - 1.8, right - left, 5.0, (0.93, 0.94, 0.96));
                    pen.color(NAVY);
                } else {
                    pen.fill(left, y - 2.2, right - left, 6.0, NAVY);
                    pen.color((1.0, 1.0, 1.0));
                }
                let bar = index.checked_sub(1).filter(|_| !compact).and_then(|i| match &doc.blocks[i] {
                    SofBlock::Bar(title, _) => Some(title),
                    _ => None,
                });
                for (i, c) in tb.cols.iter().enumerate() {
                    let label = match bar {
                        Some(title) if i == 0 => title,
                        _ => &c.0,
                    };
                    if c.2 { pen.right(label, 6.6, xs[i].1 - 1.8, y, true) } else { pen.text(label, if i == 0 && bar.is_some() { 7.0 } else { 6.6 }, xs[i].0 + 1.8, y, true) }
                }
                y -= if compact { 5.2 } else { 7.0 };
                for row in &tb.rows {
                    let cells: Vec<Vec<String>> = row.iter().enumerate().map(|(i, v)| wrap_mm(if v.is_empty() { "-" } else { v }, 6.8, xs.get(i).map(|x| x.1 - x.0 - 3.6).unwrap_or(30.0))).collect();
                    let n = cells.iter().map(|c| c.len()).max().unwrap_or(1) as f32;
                    room!(n * 3.3 + 3.0);
                    for (i, lines) in cells.iter().enumerate() {
                        let Some(&(x0, x1)) = xs.get(i) else { continue };
                        // Status hasil tes: Lulus hijau, Tidak lulus merah.
                        pen.color(match lines.first().map(String::as_str) {
                            Some("Lulus" | "Pass") => (0.07, 0.50, 0.36),
                            Some("Tidak lulus" | "Fail") => (0.70, 0.13, 0.13),
                            _ => INK,
                        });
                        let ra = tb.cols.get(i).map(|c| c.2).unwrap_or(false);
                        for (j, l) in lines.iter().enumerate() {
                            if ra { pen.right(l, 6.8, x1 - 1.8, y - j as f32 * 3.3, false) } else { pen.text(l, 6.8, x0 + 1.8, y - j as f32 * 3.3, false) }
                        }
                    }
                    let sep = y - (n - 1.0) * 3.3 - if compact { 1.6 } else { 2.2 };
                    pen.line(left, sep, right, sep, RULE, 0.3);
                    y = sep - if compact { 3.0 } else { 3.8 };
                }
                y -= 2.0;
            }
        }
    }
    for (title, rows) in &doc.sections {
        room!(12.0);
        if doc.bars {
            // Formulir Berlangganan (kanvas): bilah navy bernomor, isi dua kolom.
            pen.fill(left, y - 2.2, right - left, 6.2, NAVY);
            pen.color((1.0, 1.0, 1.0));
            pen.text(&title.to_uppercase(), 7.3, left + 2.0, y, true);
            y -= 8.2;
            let half = (right - left) / 2.0;
            let (label_w, value_w) = (27.0_f32, half - 30.0);
            for pair in rows.chunks(2) {
                let wrapped: Vec<_> = pair.iter().map(|(k, v)| (runs(k, 7.0, label_w - 1.0), runs(v, 7.3, value_w))).collect();
                let h = wrapped.iter().map(|(k, v)| k.len().max(v.len())).max().unwrap_or(1) as f32 * 3.5 + 1.4;
                room!(h);
                for (col, (k, v)) in wrapped.iter().enumerate() {
                    let x = left + 1.0 + col as f32 * half;
                    pen.runs(k, 7.0, x, y, 3.3, MUTED, false);
                    pen.runs(v, 7.3, x + label_w, y, 3.5, INK, false);
                }
                y -= h;
            }
            y -= 3.0;
        } else {
            // SPK/SAC/SHC (kanvas): daftar label–nilai satu kolom; judul kecil navy bila ada.
            // Kanvas tidak memberi judul bagian di sini: semua baris satu daftar.
            let _ = title;
            let label_w = 33.0_f32;
            for (k, v) in rows {
                let (kl, lines) = (runs(k, 7.6, label_w - 1.0), runs(v, 7.6, right - left - label_w));
                let h = kl.len().max(lines.len()) as f32 * 3.8 + 1.4;
                room!(h);
                pen.runs(&kl, 7.6, left, y, 3.8, MUTED, false);
                pen.runs(&lines, 7.6, left + label_w, y, 3.8, INK, false);
                y -= h;
            }
            y -= 3.0;
        }
    }
    for tb in &doc.tables {
        room!(20.0);
        if let Some(title) = tb.title.as_ref().filter(|t| !tb.cols.iter().any(|c| &c.0 == *t)) {
            pen.color(NAVY);
            pen.text(title, 7.8, left, y, true);
            y -= 5.0;
        }
        // Kolom pertama mengisi sisa lebar; kolom lain memakai lebar tetap dari kanan.
        let fixed: f32 = tb.cols.iter().skip(1).map(|c| c.1).sum();
        let mut xs = vec![(left, right - fixed - 3.0)];
        let mut x = right - fixed;
        for c in tb.cols.iter().skip(1) {
            xs.push((x, x + c.1));
            x += c.1;
        }
        let head_extra = if columns { 3.0 } else { 0.0 };
        let head_row = |pen: &Pen, y: f32| {
            pen.fill(left, y - 2.6 - head_extra, right - left, 7.4 + head_extra, NAVY);
            pen.color((1.0, 1.0, 1.0));
            for (i, c) in tb.cols.iter().enumerate() {
                let pad = if i > 0 { 4.0 } else { 1.8 };
                let (id, en) = split_langs(&c.0);
                if c.2 { pen.right(&id, 7.3, xs[i].1 - 1.8, y, true) } else { pen.text(&id, 7.3, xs[i].0 + pad, y, true) }
                if en != id {
                    let x = if c.2 { xs[i].1 - 1.8 - width_mm(&en, 6.4, false) } else { xs[i].0 + pad };
                    pen.layer.use_text(ascii(&en), 6.4, Mm(x), Mm(y - 3.1), pen.italic);
                }
            }
        };
        head_row(&pen, y);
        y -= 9.4 + head_extra;
        for row in &tb.rows {
            let cells: Vec<Vec<(String, bool)>> = row.iter().enumerate().map(|(i, v)| runs(if v.is_empty() { "-" } else { v }, 7.6, xs.get(i).map(|x| x.1 - x.0 - 5.0).unwrap_or(30.0))).collect();
            let n = cells.iter().map(|c| c.len()).max().unwrap_or(1) as f32;
            room!(n * 3.8 + 4.0);
            for (i, lines) in cells.iter().enumerate() {
                let Some(&(x0, x1)) = xs.get(i) else { continue };
                let right_align = tb.cols.get(i).map(|c| c.2).unwrap_or(false);
                // Kolom status "Lulus" hijau (kanvas SAC).
                let pass = lines.first().map(|l| l.0 == "Lulus" || l.0 == "Pass").unwrap_or(false);
                let color = if pass { (0.07, 0.50, 0.36) } else { INK };
                let pad = if i > 0 { 4.0 } else { 1.8 };
                if right_align {
                    pen.color(color);
                    for (j, (l, _)) in lines.iter().enumerate() {
                        pen.right(l, 7.6, x1 - 1.8, y - j as f32 * 3.8, pass);
                    }
                } else {
                    pen.runs(lines, 7.6, x0 + pad, y, 3.8, color, pass);
                }
            }
            let sep = y - (n - 1.0) * 3.8 - 2.6;
            pen.line(left, sep, right, sep, RULE, 0.3);
            y = sep - 4.6;
        }
        y -= 2.0;
    }
    if !doc.checklist.is_empty() {
        room!(12.0);
        pen.color(NAVY);
        pen.text(&t("Work checklist"), 7.8, left, y, true);
        y -= 5.2;
        let half = (right - left) / 2.0;
        for pair in doc.checklist.chunks(2) {
            let wrapped: Vec<Vec<(String, bool)>> = pair.iter().map(|c| runs(c, 7.4, half - 9.0)).collect();
            let h = wrapped.iter().map(|w| w.len()).max().unwrap_or(1) as f32 * 3.7 + 1.4;
            room!(h);
            for (col, lines) in wrapped.iter().enumerate() {
                let x = left + col as f32 * half;
                pen.frame(x, y - 0.6, 2.8, 2.8, 0.3);
                pen.runs(lines, 7.4, x + 4.6, y, 3.7, INK, false);
            }
            y -= h;
        }
        y -= 3.0;
    }
    if doc.times {
        room!(12.0);
        for (i, label) in [t("Start time"), t("Finish time")].iter().enumerate() {
            pen.color(MUTED);
            pen.text(label, 7.6, left, y, false);
            let vx = left + if columns { 46.0 } else { 33.0 };
            pen.color(INK);
            let v = if i == 0 { doc.time_values.0.clone() } else { doc.time_values.1.clone() };
            pen.text(&v.unwrap_or_else(|| "........ : ........ WIB".into()), 7.6, vx, y, false);
            y -= 5.2;
        }
        y -= 3.0;
    }
    if !doc.items.is_empty() {
        room!(20.0);
        let (c_kind, c_desc, c_qty, c_unit, c_amt) = (left, left + 24.0, 136.0, 164.0, right);
        pen.fill(left - 2.5, y - 2.6, right - left + 5.0, 7.6, TINT);
        pen.color(MUTED);
        pen.text(&t("Type"), 7.5, c_kind, y, true);
        pen.text(&t("Description"), 7.5, c_desc, y, true);
        pen.right(&t("Qty"), 7.5, c_qty, y, true);
        pen.right(&t("Unit price"), 7.5, c_unit, y, true);
        pen.right(&t("Amount"), 7.5, c_amt, y, true);
        y -= 9.0;
        for (kind, desc, qty, unit, amount) in &doc.items {
            let lines = wrap_mm(desc, 8.6, c_qty - c_desc - 14.0);
            room!(lines.len() as f32 * 4.1 + 4.0);
            pen.color(MUTED);
            pen.text(kind, 7.5, c_kind, y, true);
            pen.color(INK);
            for (i, l) in lines.iter().enumerate() {
                pen.text(l, 8.6, c_desc, y - i as f32 * 4.1, false);
            }
            pen.right(qty, 8.6, c_qty, y, false);
            pen.right(&format_idr(*unit), 8.6, c_unit, y, false);
            pen.right(&format_idr(*amount), 8.6, c_amt, y, true);
            let sep = y - (lines.len() as f32 - 1.0) * 4.1 - 2.2;
            pen.line(left - 2.5, sep, right + 2.5, sep, RULE, 0.3);
            y = sep - 4.8;
        }
        for (label, amount, strong) in &doc.totals {
            room!(6.0);
            pen.color(if *strong { INK } else { MUTED });
            pen.text(label, if *strong { 9.5 } else { 8.6 }, 128.0, y, *strong);
            pen.color(INK);
            pen.right(&format_idr(*amount), if *strong { 10.0 } else { 8.6 }, right, y, *strong);
            y -= if *strong { 6.0 } else { 5.0 };
        }
        y -= 3.0;
    }
    if let Some(po) = &doc.po {
        // Seperti penawaran tanpa kolom Disc (PO tidak punya diskon): No | Deskripsi | Jml | Harga Satuan | Jumlah, lalu Subtotal/DPP/PPN/Total.
        let (c_desc, c_qty, c_unit, c_amt) = (left + 11.0, 141.0, 167.0, right - 1.8);
        y -= 2.0;
        room!(20.0);
        pen.fill(left, y - 2.6, right - left, 7.4, NAVY);
        pen.color((1.0, 1.0, 1.0));
        pen.text("No", 7.3, left + 1.8, y, true);
        pen.text(&t("Description"), 7.3, c_desc, y, true);
        pen.right(&t("Qty"), 7.3, c_qty, y, true);
        pen.right(&t("Unit price"), 7.3, c_unit, y, true);
        pen.right(&t("Amount"), 7.3, c_amt, y, true);
        y -= 8.2;
        for (i, (desc, kind, qty, unit, vat, total)) in po.rows.iter().enumerate() {
            let lines = wrap_mm(desc, 7.6, c_qty - c_desc - 18.0);
            let h = lines.len() as f32 * 3.8;
            room!(h + 8.0);
            pen.color(INK);
            pen.text(&(i + 1).to_string(), 7.6, left + 1.8, y, false);
            for (j, l) in lines.iter().enumerate() {
                pen.text(l, 7.6, c_desc, y - j as f32 * 3.8, false);
            }
            pen.right(qty, 7.6, c_qty, y, false);
            pen.right(&format_idr(*unit), 7.6, c_unit, y, false);
            pen.right(&format_idr(*total - *vat), 7.6, c_amt, y, false);
            pen.color(MUTED);
            pen.text(kind, 6.6, c_desc, y - h, false);
            let sep = y - h - 2.4;
            pen.line(left, sep, right, sep, RULE, 0.3);
            y = sep - 5.2;
        }
        let vat: i64 = po.rows.iter().map(|r| r.4).sum();
        let subtotal = po.total - vat;
        let mut rows = vec![(t("Subtotal"), subtotal)];
        if vat > 0 {
            rows.push((t("DPP (11/12)"), crate::calc::compute_totals(&[crate::calc::Line { description: String::new(), quantity: rust_decimal::Decimal::ONE, unit_price: subtotal }], true).dpp));
            rows.push((t("PPN 12%"), vat));
        }
        room!(rows.len() as f32 * 4.4 + 16.0);
        let tl = 128.0;
        for (k, v) in &rows {
            pen.color(INK);
            pen.text(k, 7.6, tl, y, false);
            pen.right(&format_idr(*v), 7.6, right - 1.8, y, false);
            y -= 4.4;
        }
        pen.line(tl - 1.5, y + 2.6, right, y + 2.6, 0.2, 0.4);
        y -= 0.6;
        pen.color(NAVY);
        pen.text(&t("Total"), 7.8, tl, y, true);
        pen.right(&format_idr(po.total), 7.8, right - 1.8, y, true);
        y -= 5.6;
        pen.color(MUTED);
        let words = format!("{}: {}", t("In words"), words_of(po.total));
        for (l, _) in runs(&words, 6.8, right - left) {
            pen.layer.use_text(ascii(&l), 6.8, Mm(right - width_mm(&l, 6.8, false) - 1.0), Mm(y), &italic);
            y -= 3.4;
        }
        y -= 4.0;
    }
    if !doc.terms.is_empty() {
        room!(12.0);
        pen.color(NAVY);
        pen.text(doc.terms_title.as_deref().unwrap_or(&t("Terms & conditions")), 7.8, left, y, true);
        y -= 4.8;
        let col_w = (right - left - 6.0) / 2.0;
        let wrapped: Vec<Vec<(String, bool)>> = doc.terms.iter().map(|x| justified(&split_langs(x).0, 6.9, col_w - 6.0)).collect();
        let heights: Vec<f32> = wrapped.iter().map(|l| l.len() as f32 * 3.4 + 0.8).collect();
        let signing = !doc.signers.is_empty() && doc.blocks.is_empty() && doc.articles.is_empty();
        let reserve = if signing { 54.0 + if doc.closing.is_some() { 14.0 } else { 0.0 } } else { 0.0 };
        let mut from = 0;
        while from < wrapped.len() {
            let (left_end, end, last) = split_columns(&heights, from, y - bottom, reserve);
            y = pen.term_columns(&wrapped, from, left_end, end, left, y, col_w, 6.9, 3.4);
            from = end;
            if !last && from < wrapped.len() {
                room!(1000.0);
            }
        }
        y -= 3.0;
    }
    for (title, body) in &doc.articles {
        let (a, c) = split_langs(title);
        if columns {
            room!(19.0);
            let half = (right - left) / 2.0;
            pen.color(NAVY);
            pen.text(&c, 7.6, left, y, true);
            pen.text(&a, 7.6, left + half + 4.0, y, true);
        } else {
            room!(8.0 + 3.6 * runs(body, 7.2, right - left).len().min(3) as f32);
            pen.color(NAVY);
            pen.text(title, 7.6, left, y, true);
        }
        y -= 4.2;
        para!(body, 7.2, 3.6);
        y -= 2.4;
    }
    if let Some(c) = &doc.closing {
        para!(c, 7.6, 4.0);
        y -= 2.0;
    }
    if !doc.signers.is_empty() && !doc.blocks.iter().any(|b| matches!(b, SofBlock::Signatures)) {
        // The signature block must stay above the swoosh on the right (≥ 46 mm).
        room!(46.0);
        draw_signers(&pen, doc, y - 4.0, columns, lang);
    }
    // Setiap halaman: kop, judul, "No.", "Tanggal, Halaman X dari Y", footer (kanvas).
    let n = pages.len();
    for (i, (p, l)) in pages.iter().enumerate() {
        let pg = Pen { layer: pdf.get_page(*p).get_layer(*l), regular: &regular, bold: &bold, italic: &italic };
        draw_letterhead(&pg, head, doc.line.as_deref(), doc.email.as_deref().unwrap_or(&head.email_billing), right);
        let (title, title_en) = split_langs(&doc.title);
        let shift = if title != title_en || doc.subtitle.is_some() { 1.6 } else { 0.0 };
        pg.color(NAVY);
        pg.right(&title, 13.5, right, 263.0 + shift, true);
        pg.color(MUTED);
        if title != title_en {
            let en = ascii(&title_en);
            pg.layer.use_text(en.clone(), 8.0, Mm(right - width_mm(&en, 8.0, false)), Mm(260.0), &italic);
        }
        if let Some(sub) = doc.subtitle.as_ref().filter(|_| title == title_en) {
            let sub = ascii(sub);
            pg.layer.use_text(sub.clone(), 8.0, Mm(right - width_mm(&sub, 8.0, false)), Mm(260.0), &italic);
        }
        pg.right(&format!("No. {}", doc.number), 6.9, right, 258.2 - shift, false);
        let date = if n > 1 { format!("{} {}, {} {} {} {}", t("Date"), fmt(doc.issue_date), t("Page"), i + 1, t("of"), n) } else { format!("{} {}", t("Date"), fmt(doc.issue_date)) };
        pg.right(&date, 6.9, right, 253.9 - shift, false);
        if let Some(status) = &doc.status {
            pg.right(status, 6.9, right, 250.3 - shift, true);
        }
        draw_footer_opts(&pg, head, doc.paraf);
    }
    pdf.save_to_bytes()
}

const SK_MD: &str = include_str!("../../docs/SK_PENAWARAN.md");

/// Poin S&K penawaran per lini (template General) dari docs/SK_PENAWARAN.md; untuk calon pelanggan poin KYC disisipkan sebelum poin terakhir.
/// Template S&K untuk penawaran: CLOUD, NETWORK, TRANSIT, KSO atau MANAGED.
/// Network dipilih dari item: IP Transit → TRANSIT, KSO/Kerja Sama Operasi → KSO, selain itu NETWORK (General).
/// S&K template for a quotation: the template set on the category of a catalogue product in the quotation
/// (Transit/KSO, Wise Network only) wins; otherwise the item names decide (see `sk_key`).
pub async fn sk_key_for(db: &sqlx::PgPool, service_line: Option<&str>, item_names: &[&str]) -> AppResult<String> {
    let line = service_line.unwrap_or("CLOUD");
    let names: Vec<String> = item_names.iter().map(|n| n.trim().to_lowercase()).collect();
    // 1. Extra template bound to the category of a catalogue product in the quotation (same line).
    let extra: Option<Uuid> = sqlx::query_scalar(
        "SELECT t.id FROM products p JOIN product_categories pc ON pc.id = p.category_id JOIN quote_term_templates t ON t.id = pc.sk_template_id
         WHERE t.service_line::text = $1 AND lower(p.name) = ANY($2) ORDER BY t.name LIMIT 1",
    )
    .bind(line)
    .bind(&names)
    .fetch_optional(db)
    .await?;
    if let Some(id) = extra {
        return Ok(id.to_string());
    }
    // 2. Built-in Transit/KSO template of the category (Wise Network only).
    if line == "NETWORK" {
        let cat: Option<String> = sqlx::query_scalar(
            "SELECT pc.sk_template FROM products p JOIN product_categories pc ON pc.id = p.category_id
             WHERE pc.service_line = 'NETWORK' AND pc.sk_template IN ('TRANSIT', 'KSO') AND lower(p.name) = ANY($1)
             ORDER BY (pc.sk_template = 'KSO') DESC LIMIT 1",
        )
        .bind(&names)
        .fetch_optional(db)
        .await?;
        if let Some(c) = cat {
            return Ok(c);
        }
    }
    // 3. Item names.
    Ok(sk_key(service_line, item_names).to_string())
}

/// A Wise Network KSO (Kerja Sama Operasi) quotation: priced without DPP/PPN rows (KSO is billed separately).
pub async fn is_kso_quote(db: &sqlx::PgPool, service_line: Option<&str>, item_names: &[&str]) -> AppResult<bool> {
    if service_line != Some("NETWORK") {
        return Ok(false);
    }
    if sk_key_for(db, service_line, item_names).await? == "KSO" {
        return Ok(true);
    }
    let names: Vec<String> = item_names.iter().map(|n| n.trim().to_lowercase()).collect();
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM products p JOIN product_categories pc ON pc.id = p.category_id
          WHERE pc.service_line = 'NETWORK' AND pc.sk_template = 'KSO' AND lower(p.name) = ANY($1))",
    )
    .bind(&names)
    .fetch_one(db)
    .await?)
}

pub fn sk_key(service_line: Option<&str>, item_names: &[&str]) -> &'static str {
    let has = |w: &str| item_names.iter().any(|n| n.to_lowercase().contains(w));
    match service_line.unwrap_or("CLOUD") {
        "NETWORK" if has("kso") || has("kerja sama operasi") || has("partnership") || has("kemitraan") => "KSO",
        "NETWORK" if has("transit") => "TRANSIT",
        "NETWORK" => "NETWORK",
        "MANAGED" => "MANAGED",
        _ => "CLOUD",
    }
}

/// Dokumen pelanggan perorangan: tanpa PPN, bea meterai, faktur pajak, dan data perusahaan.
pub fn personal_terms(point: &str) -> String {
    [
        ("belum termasuk PPN 12% (DPP 11/12), bea meterai, biaya layanan", "belum termasuk biaya layanan"),
        ("data perusahaan dan dokumen KYC", "data diri dan dokumen KYC"),
        ("Harga satuan belum termasuk PPN 12% (DPP 11/12) dan bea meterai. ", ""),
        ("sejak SOF dan MSA ditandatangani", "sejak SOF ditandatangani"),
        ("(SOF) dan Perjanjian Kerja Sama (MSA), yang ditandatangani bersama sebelum layanan diaktifkan", "(SOF)"),
        ("(SOF) dan Perjanjian Kerja Sama (MSA)", "(SOF)"),
        ("rekening resmi perusahaan yang tercantum", "rekening yang tercantum"),
        ("nama pelanggan dan perusahaan", "nama pelanggan"),
        ("Kuitansi dan faktur pajak diterbitkan", "Kuitansi diterbitkan"),
        ("the company's official account stated", "the account stated"),
        ("the customer and company name", "the customer name"),
        ("The receipt and tax invoice are", "The receipt is"),
    ]
    .iter()
    .fold(point.to_string(), |s, (a, b)| s.replace(a, b))
}

/// Angka di S&K yang mengikuti portal: `{masa_berlaku}` (hari, dari tanggal penawaran) dan `{jatuh_tempo}` (Pengaturan).
pub fn fill_terms(point: &str, valid_days: i64, due_days: i64) -> String {
    let words = |n: i64| format!("{n} ({})", in_words("id", n).trim_end_matches(" rupiah"));
    point.replace("{masa_berlaku}", &words(valid_days)).replace("{jatuh_tempo}", &due_days.to_string())
}

/// Menyesuaikan poin S&K dengan isi penawaran: poin `[colo]` hanya untuk colocation (`colo` = daya bawaan produk),
/// `{daya}`, `{tahan_perangkat}`, dan `{instalasi}` (hari kerja yang diisi sales).
pub fn doc_terms(points: &[String], colo: Option<&str>, install_days: Option<i16>) -> Vec<String> {
    let install = match install_days {
        Some(d) => format!("paling lambat {d} hari kerja"),
        None => "dalam 1–30 hari kerja, paling lambat 60 hari kerja,".to_string(),
    };
    let power = colo.filter(|c| !c.is_empty()).unwrap_or("batas pada rincian layanan");
    let hold = if colo.is_some() { ". Perangkat colocation kami tahan sampai seluruh tagihan lunas, termasuk apabila pelanggan berhenti berlangganan. Perangkat yang tidak ditebus dalam 6 (enam) bulan sejak pemberitahuan tertulis dapat kami jual atau lelang" } else { "" };
    points
        .iter()
        .filter_map(|p| match p.strip_prefix("[colo] ") {
            Some(rest) => colo.map(|_| rest),
            None => Some(p.as_str()),
        })
        .map(|p| p.replace("{daya}", power).replace("{tahan_perangkat}", hold).replace("{instalasi}", &install).replace("{harga_daya}", ""))
        .collect()
}

/// Isi bawaan template dari docs/SK_PENAWARAN.md.
pub fn sk_default(key: &str) -> Vec<String> {
    let head = match key {
        "KSO" => "## Wise Network Partnership",
        "TRANSIT" => "## Wise Network Transit",
        "NETWORK" => "## Wise Network General",
        "MANAGED" => "## Wise Managed",
        _ => "## Wise Cloud",
    };
    let Some(start) = SK_MD.find(head) else { return Vec::new() };
    let rest = &SK_MD[start + head.len()..];
    let end = rest.find("\n## ").unwrap_or(rest.len());
    rest[..end]
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let (num, text) = l.split_once(". ")?;
            num.chars().all(|c| c.is_ascii_digit()).then(|| text.trim().to_string())
        })
        .collect()
}

/// Poin KYC untuk penawaran calon pelanggan (disisipkan sebelum poin terakhir).
pub fn sk_kyc() -> Option<String> {
    SK_MD.lines().find_map(|l| l.strip_prefix("> ")).map(|s| s.trim().to_string())
}

/// S&K yang berlaku: salinan di penawaran → template di Pengaturan → isi bawaan.
pub async fn sk_points_for(db: &sqlx::PgPool, snapshot: Option<Vec<String>>, key: &str, prospect: bool) -> AppResult<Vec<String>> {
    if let Some(s) = snapshot.filter(|s| !s.is_empty()) {
        return Ok(s);
    }
    let mut points = if let Ok(id) = Uuid::parse_str(key) {
        // Extra template; if it was removed meanwhile, the line's general terms.
        let row: Option<(Vec<String>, String)> = sqlx::query_as("SELECT points, service_line::text FROM quote_term_templates WHERE id = $1").bind(id).fetch_optional(db).await?;
        match row {
            Some((p, _)) if !p.is_empty() => p,
            Some((_, line)) => Box::pin(sk_points_for(db, None, &line, false)).await?,
            None => sk_default("CLOUD"),
        }
    } else {
        let saved: Option<Vec<String>> = sqlx::query_scalar("SELECT points FROM quote_terms WHERE key = $1").bind(key).fetch_optional(db).await?;
        saved.filter(|p| !p.is_empty()).unwrap_or_else(|| sk_default(key))
    };
    if prospect && !points.is_empty() {
        if let Some(kyc) = sk_kyc() {
            let at = points.len() - 1;
            points.insert(at, kyc);
        }
    }
    Ok(points)
}

#[allow(dead_code)]
pub fn sk_points(service_line: Option<&str>, prospect: bool, item_names: &[&str]) -> Option<Vec<String>> {
    let head = match sk_key(service_line, item_names) {
        "KSO" => "## Wise Network Partnership",
        "TRANSIT" => "## Wise Network Transit",
        "NETWORK" => "## Wise Network General",
        "MANAGED" => "## Wise Managed",
        _ => "## Wise Cloud",
    };
    let start = SK_MD.find(head)?;
    let rest = &SK_MD[start + head.len()..];
    let end = rest.find("\n## ").unwrap_or(rest.len());
    let mut points: Vec<String> = rest[..end]
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let (num, text) = l.split_once(". ")?;
            num.chars().all(|c| c.is_ascii_digit()).then(|| text.trim().to_string())
        })
        .collect();
    if points.is_empty() {
        return None;
    }
    if prospect {
        if let Some(kyc) = SK_MD.lines().find_map(|l| l.strip_prefix("> ")) {
            let at = points.len() - 1;
            points.insert(at, kyc.trim().to_string());
        }
    }
    Some(points)
}

#[cfg(test)]
mod file_name_tests {
    #[test]
    fn personal_terms_drop_vat_and_company() {
        let terms: Vec<String> = ["CLOUD", "MANAGED"].iter().flat_map(|k| super::sk_default(k)).map(|x| super::personal_terms(&x)).collect();
        assert!(terms.iter().all(|x| !x.contains("PPN 12%") && !x.contains("meterai")), "{terms:?}");
    }

    #[test]
    fn network_terms_follow_the_service() {
        let all = super::sk_default("NETWORK");
        let fiber = super::net_terms(&all, true, false, "CYBER1");
        let link = super::net_terms(&all, false, false, "CYBER1 atau IDC 3D");
        assert!(fiber.iter().chain(&link).all(|x| !x.starts_with('[') && !x.contains("{titik")));
        assert!(fiber.iter().any(|x| x.contains("perizinan area")) && !fiber.iter().any(|x| x.contains("CYBER1")));
        assert!(link.iter().any(|x| x.contains("CYBER1 atau IDC 3D")));
        for key in ["NETWORK", "TRANSIT"] {
            let t = super::sk_default(key).join(" ");
            assert!(t.contains("penuh sisa masa kontrak") && t.contains("1 (satu) bulan") && t.contains("uji coba 7") && !t.contains("50%"));
        }
    }

    #[test]
    fn number_then_company() {
        let cloud = super::sk_default("CLOUD");
        assert!(super::doc_terms(&cloud, None, Some(14)).len() < super::doc_terms(&cloud, Some("10 A"), Some(14)).len());
        assert!(super::doc_terms(&cloud, Some("10 A"), None).iter().all(|x| !super::fill_terms(x, 14, 7).contains('{') && !x.starts_with('[')));
        assert!(cloud.iter().all(|x| !super::personal_terms(x).contains("MSA")));
        assert_eq!(super::pdf_file_name(Some("INV-ENT/ATT/26/12/0002"), "document", "PT Nusantara Data Prima"), "INV-ENT-ATT-26-12-0002_PTNusantaraDataPrima");
        assert_eq!(super::pdf_file_name(None, "document", "CV Fifa \"Pay\"  Indonesia"), "document_CVFifaPayIndonesia");
        assert_eq!(super::pdf_file_name(Some("PO/1"), "po", ""), "PO-1");
    }
}
