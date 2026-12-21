//! Server-side PDF for billing documents: logo of the service line (Wise Cloud / Network / Managed, or the
//! company logo for merged documents), letterhead with the three offices, line kinds (MRC/OTC/Biaya Jasa/
//! Harga Perangkat), Coretax totals, payment block (berfaktur → company accounts, non-faktur → personal
//! accounts), PAID mark and a stamp box on paid enterprise receipts above Rp 5 juta.

use super::shared::{doc_items, doc_label, my_customer, BillingDoc, BillingItem, DOC_SELECT};
use crate::auth::CurrentUser;
use crate::calc;
use crate::error::{AppError, AppResult};
use crate::i18n;
use crate::render::{format_idr, BRAND_LEGAL, BRAND_TAGLINE};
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

struct BillTo {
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
    let (bytes, name) = build_pdf(&state, doc, &user.language).await?;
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
/// customer, or — for a quotation to a prospect — from the prospect (name, phone, email only).
pub async fn build_pdf(state: &AppState, doc: BillingDoc, lang: &str) -> AppResult<(Vec<u8>, String)> {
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
            BillTo {
                npwp,
                address,
                phone,
                contact_name: contact.as_ref().map(|c| c.0.clone()),
                contact_email: contact.as_ref().map(|c| c.1.clone()),
                contact_phone: contact.and_then(|c| c.2),
            }
        }
        (None, Some(pid)) => {
            let (email, phone): (String, String) = sqlx::query_as("SELECT email, phone FROM prospects WHERE id = $1").bind(pid).fetch_one(&state.db).await?;
            BillTo { npwp: None, address: None, phone: Some(phone), contact_name: None, contact_email: Some(email), contact_phone: None }
        }
        (None, None) => return Err(AppError::NotFound),
    };
    let lang = lang.to_string();
    let head = Letterhead::load(&state.db, &state.cfg).await?;
    let name: String = doc_number_file(&doc);
    // S&K penawaran versi Indonesia: salinan di penawaran → template Pengaturan → isi bawaan.
    let sk = if doc.doc_type == "QUO" && lang == "id" {
        let descs: Vec<&str> = items.iter().map(|i| i.description.as_str()).collect();
        let snapshot: Option<Vec<String>> = sqlx::query_scalar("SELECT terms_snapshot FROM billing_documents WHERE id = $1").bind(doc.id).fetch_one(&state.db).await?;
        Some(sk_points_for(&state.db, snapshot, &sk_key_for(&state.db, doc.service_line.as_deref(), &descs).await?, doc.customer_id.is_none()).await?)
    } else {
        None
    };
    let bytes = tokio::task::spawn_blocking(move || render(&doc, &items, &bill_to, &lang, &head, sk))
        .await
        .map_err(|e| anyhow::anyhow!(e))?
        .map_err(|e| anyhow::anyhow!("pdf: {e}"))?;
    Ok((bytes, name))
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
    };
    let items = vec![BillingItem { description: desc.into(), quantity: rust_decimal::Decimal::ONE, unit_price: price, amount: price, line_kind: "MRC".into() }];
    let bill = BillTo { npwp: None, address: None, phone: Some("+62 812-0000-0000".into()), contact_name: Some("Nama PIC".into()), contact_email: Some("pic@contoh.co.id".into()), contact_phone: None };
    let sk = if points.is_empty() { None } else { Some(points) };
    let bytes = tokio::task::spawn_blocking(move || render(&doc, &items, &bill, "id", &head, sk))
        .await
        .map_err(|e| anyhow::anyhow!(e))?
        .map_err(|e| anyhow::anyhow!("pdf: {e}"))?;
    Ok(bytes)
}

fn doc_number_file(doc: &BillingDoc) -> String {
    doc.doc_number.clone().unwrap_or_else(|| "document".into()).chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// Built-in PDF fonts only cover Latin-1; keep text printable.
fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '—' | '–' => '-',
            '·' => '-',
            '‘' | '’' => '\'',
            '“' | '”' => '"',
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
    let table = if bold { &HELVETICA_BOLD } else { &HELVETICA };
    let units: u32 = s.chars().map(|c| (c as u32).checked_sub(32).and_then(|i| table.get(i as usize)).map_or(556, |w| u32::from(*w))).sum();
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
}

impl Pen<'_> {
    fn color(&self, (r, g, b): (f32, f32, f32)) {
        self.layer.set_fill_color(Color::Rgb(Rgb::new(r, g, b, None)));
    }
    fn text(&self, s: &str, size: f32, x: f32, y: f32, bold: bool) {
        self.layer.use_text(ascii(s), size, Mm(x), Mm(y), if bold { self.bold } else { self.regular });
    }
    fn right(&self, s: &str, size: f32, x_right: f32, y: f32, bold: bool) {
        let s = ascii(s);
        self.text(&s, size, x_right - width_mm(&s, size, bold), y, bold);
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

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "MRC" => "MRC",
        "OTC" => "OTC",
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

fn render(doc: &BillingDoc, items: &[BillingItem], bill: &BillTo, lang: &str, head: &Letterhead, sk: Option<Vec<String>>) -> Result<Vec<u8>, printpdf::Error> {
    let t = |s: &str| i18n::tr_in(lang, s);
    let fmt = |d: chrono::NaiveDate| {
        let m = i18n::tr_in(lang, MONTHS[chrono::Datelike::month0(&d) as usize]);
        format!("{:02} {} {}", chrono::Datelike::day(&d), m, chrono::Datelike::year(&d))
    };
    let ent = doc.customer_type == "ENT";
    // KSO quotation: saved without VAT although the customer is an enterprise.
    let no_vat = ent && doc.doc_type == "QUO" && doc.service_line.as_deref() == Some("NETWORK") && doc.vat == 0 && doc.subtotal > 0;
    let number = doc.doc_number.clone().unwrap_or_default();
    let (pdf, p1, l1) = PdfDocument::new(number.clone(), Mm(210.0), Mm(297.0), "page");
    let regular = pdf.add_builtin_font(BuiltinFont::Helvetica)?;
    let bold = pdf.add_builtin_font(BuiltinFont::HelveticaBold)?;
    let mut pen = Pen { layer: pdf.get_page(p1).get_layer(l1), regular: &regular, bold: &bold };
    let (left, right) = (16.0_f32, 194.0_f32);
    // Judul dokumen (kanvas): PENAWARAN HARGA, FAKTUR TAGIHAN, KUITANSI; versi Inggris QUOTATION / INVOICE / RECEIPT.
    let label = match doc.doc_type.as_str() {
        "QUO" => t("QUOTATION"),
        "INV" if doc.status == "PAID" => t("PAID INVOICE"),
        "INV" => t("INVOICE"),
        "PO" => t("PURCHASE ORDER"),
        _ => doc_label(&doc.doc_type).to_uppercase(),
    };

    let footer = |pen: &Pen| draw_footer(pen, head, &number, lang);

    // ── Header as on the company KOP: logo (per service line) left, contacts with icons right;
    //    then the document title and number above a brand rule.
    draw_letterhead(&pen, head, doc.service_line.as_deref(), head.letterhead_email(&doc.doc_type), right);
    // Title and number right-aligned under the contacts, no rule.
    pen.color(INK);
    pen.right(&label, 19.0, right, 260.0, true);
    pen.color(MUTED);
    pen.right(&number, 9.5, right, 254.6, true);

    // ── Parties: bill to (left), document facts (right)
    let mut y = 246.0;
    pen.color(MUTED);
    pen.text(&t(if doc.doc_type == "QUO" { "To" } else { "Bill to" }), 7.5, left, y, true);
    pen.color(INK);
    pen.text(&doc.customer_name, 11.5, left, y - 5.5, true);
    let mut by = y - 10.5;
    let mut info = |s: String| {
        pen.text(&s, 8.5, left, by, false);
        by -= 4.2;
    };
    // Address (as typed, max four lines) and phone, then identifiers and the billing contact.
    if let Some(a) = bill.address.as_deref() {
        for l in a.lines().flat_map(|l| wrap_mm(l, 8.5, 92.0)).take(4) {
            info(l);
        }
    }
    let phone = bill.phone.as_deref().or(bill.contact_phone.as_deref()).filter(|p| !p.is_empty());
    if let Some(p) = phone {
        info(format!("{} {p}", t("Tel.")));
    }
    if let Some(code) = doc.customer_code.as_deref() {
        info(format!("{} {code}", t("Customer ID")));
    }
    if ent {
        if let Some(n) = bill.npwp.as_deref().filter(|n| !n.is_empty()) {
            info(format!("NPWP {n}"));
        }
    }
    if let Some(n) = bill.contact_name.as_deref() {
        info(format!("{} {n}", t("Attn.")));
    }
    // Billing contact's own phone only when it differs from the customer phone already shown.
    let contact_phone = bill.contact_phone.as_deref().filter(|p| Some(*p) != phone);
    let contact: Vec<&str> = [bill.contact_email.as_deref(), contact_phone].into_iter().flatten().collect();
    if !contact.is_empty() {
        info(contact.join("  |  "));
    }
    // Quotations without an explicit validity are valid for 14 days.
    let valid_until = doc.due_date.unwrap_or(doc.issue_date + chrono::Duration::days(14));
    let facts: Vec<(String, String)> = [
        Some((t("Issue date"), fmt(doc.issue_date))),
        doc.due_date.filter(|_| doc.doc_type == "INV").map(|d| (t("Due date"), fmt(d))),
        (doc.doc_type == "QUO").then(|| (t("Valid until"), fmt(valid_until))),
        Some((t("Service"), line_name(doc.service_line.as_deref()).to_string())),
        Some((t("Tax"), if no_vat { t("KSO (without DPP/PPN)") } else if ent { t("With tax invoice (PPN)") } else { t("Without tax invoice") })),
    ]
    .into_iter()
    .flatten()
    .collect();
    let fx = 128.0;
    for (i, (k, v)) in facts.iter().enumerate() {
        let fy = y - i as f32 * 5.2;
        pen.color(MUTED);
        pen.text(k, 8.0, fx, fy, false);
        pen.color(INK);
        pen.right(v, 8.5, right, fy, true);
    }
    y = by.min(y - facts.len() as f32 * 5.2) - 6.0;

    // ── Items
    let (c_no, c_kind, c_desc, c_qty, c_unit, c_amt) = (left, left + 8.0, left + 32.0, 136.0, 164.0, right);
    let desc_w = c_qty - 12.0 - c_desc;
    let table_head = |pen: &Pen, y: f32| {
        // Tinted bands bleed 2.5 mm past the margins so text and numbers sit exactly on them.
        pen.fill(left - 2.5, y - 2.6, right - left + 5.0, 7.6, TINT);
        pen.color(MUTED);
        pen.text("#", 7.5, c_no, y, true);
        pen.text(&t("Type"), 7.5, c_kind, y, true);
        pen.text(&t("Description"), 7.5, c_desc, y, true);
        pen.right(&t("Qty"), 7.5, c_qty, y, true);
        pen.right(&t("Unit price"), 7.5, c_unit, y, true);
        pen.right(&t("Amount"), 7.5, c_amt, y, true);
    };
    table_head(&pen, y);
    y -= 9.0;
    for (n, item) in items.iter().enumerate() {
        let desc = wrap_mm(&item.description, 8.8, desc_w);
        let h = desc.len() as f32 * 4.1;
        if y - h < 70.0 {
            footer(&pen);
            let (p, l) = pdf.add_page(Mm(210.0), Mm(297.0), "page");
            pen = Pen { layer: pdf.get_page(p).get_layer(l), regular: &regular, bold: &bold };
            pen.color(INK);
            pen.text(&format!("{label} {number}"), 9.0, left, 284.0, true);
            y = 274.0;
            table_head(&pen, y);
            y -= 9.0;
        }
        pen.color(MUTED);
        pen.text(&(n + 1).to_string(), 8.5, c_no, y, false);
        pen.text(&t(kind_label(&item.line_kind)), 7.5, c_kind, y, true);
        pen.color(INK);
        for (i, l) in desc.iter().enumerate() {
            pen.text(l, 8.8, c_desc, y - i as f32 * 4.1, false);
        }
        pen.right(&item.quantity.normalize().to_string(), 8.8, c_qty, y, false);
        pen.right(&format_idr(item.unit_price), 8.8, c_unit, y, false);
        pen.right(&format_idr(item.amount), 8.8, c_amt, y, true);
        // Separator just below the row's last baseline; the next row starts one line further down.
        let sep = y - (desc.len() as f32 - 1.0) * 4.1 - 2.2;
        pen.line(left - 2.5, sep, right + 2.5, sep, RULE, 0.3);
        y = sep - 4.8;
    }

    // ── Totals (new page when there is no room for totals, payment and signature)
    if y < 125.0 {
        footer(&pen);
        let (p, l) = pdf.add_page(Mm(210.0), Mm(297.0), "page");
        pen = Pen { layer: pdf.get_page(p).get_layer(l), regular: &regular, bold: &bold };
        pen.color(INK);
        pen.text(&format!("{label} {number}"), 9.0, left, 284.0, true);
        y = 270.0;
    }
    y -= 4.0;
    let tl = 128.0;
    let mut rows: Vec<(String, i64)> = vec![(t("Subtotal"), doc.subtotal)];
    if ent && !no_vat {
        rows.push((t("DPP (11/12)"), doc.dpp));
        rows.push((t("PPN 12%"), doc.vat));
    }
    for (k, v) in &rows {
        pen.color(MUTED);
        pen.text(k, 8.8, tl, y, false);
        pen.color(INK);
        pen.right(&format_idr(*v), 8.8, right, y, false);
        y -= 5.2;
    }
    y -= 2.6;
    pen.fill(tl - 3.0, y - 3.2, right - tl + 5.5, 8.6, TINT);
    pen.color(INK);
    pen.text(&t("Total"), 10.5, tl, y, true);
    pen.right(&format_idr(doc.total), 11.0, right, y, true);
    let totals_bottom = y - 6.0;

    if doc.status == "PAID" {
        pen.color((0.07, 0.50, 0.36));
        pen.text(&t("PAID"), 26.0, left, totals_bottom + 12.0, true);
        if let Some(paid) = doc.paid_at {
            pen.text(&format!("{} {}", t("Paid on"), fmt((paid + chrono::Duration::hours(7)).date_naive())), 8.0, left, totals_bottom + 6.0, false);
        }
    }

    if doc.doc_type == "QUO" {
        // ── Quotation: terms, notes, then approval (customer, left) and Admin (right).
        let kinds: Vec<&str> = items.iter().map(|i| i.line_kind.as_str()).collect();
        let mut terms = vec![format!("{} {}.", t("This quotation is valid until"), fmt(valid_until))];
        terms.push(t(if no_vat {
            "KSO prices are shown without DPP/PPN; KSO is billed separately."
        } else if ent {
            "Prices are in Rupiah; PPN 12% is calculated from DPP (11/12 of the subtotal) and a tax invoice is issued."
        } else {
            "Prices are in Rupiah and are not subject to PPN (no tax invoice)."
        }));
        if kinds.contains(&"MRC") {
            terms.push(t("Monthly fees (MRC) are invoiced in advance on the 1st of each month; the first invoice includes the pro-rated days from activation."));
        }
        if kinds.iter().any(|k| matches!(*k, "OTC" | "JASA" | "PERANGKAT")) {
            terms.push(t("One-time fees (installation, services and devices) are paid before the work starts; instalments can be agreed in the Berita Acara."));
        }
        terms.push(format!("{} {} {}", t("Invoices are due"), head.due_days(doc.service_line.as_deref()), t("days after the issue date.")));
        terms.push(t(if ent {
            "This quotation becomes binding once signed by both parties."
        } else {
            "This quotation becomes binding once you approve it in the Wise Zone portal."
        }));
        // Versi Indonesia: Syarat & Ketentuan final per lini dari docs/SK_PENAWARAN.md (kanvas), poin KYC untuk calon pelanggan.
        if lang == "id" {
            if let Some(points) = sk.clone().filter(|p| !p.is_empty()) {
                terms = vec![format!("{} {}.", t("This quotation is valid until"), fmt(valid_until))];
                terms.extend(points);
            }
        }
        let term_lines: Vec<(usize, Vec<String>)> = terms.iter().enumerate().map(|(i, x)| (i + 1, wrap_mm(x, 8.3, right - left - 6.0))).collect();
        let note_lines: Vec<String> = doc.notes.as_deref().filter(|n| !n.trim().is_empty()).map(|n| wrap_mm(n, 8.3, right - left)).unwrap_or_default().into_iter().take(6).collect();
        let needed = 6.0 + term_lines.iter().map(|(_, l)| l.len() as f32 * 4.0 + 0.8).sum::<f32>() + if note_lines.is_empty() { 0.0 } else { 7.0 + note_lines.len() as f32 * 4.0 } + 44.0;
        let mut ly = totals_bottom - 4.0;
        if ly - needed < 47.0 {
            footer(&pen);
            let (p, l) = pdf.add_page(Mm(210.0), Mm(297.0), "page");
            pen = Pen { layer: pdf.get_page(p).get_layer(l), regular: &regular, bold: &bold };
            pen.color(INK);
            pen.text(&format!("{label} {number}"), 9.0, left, 284.0, true);
            ly = 270.0;
        }
        pen.color(MUTED);
        pen.text(&t("Terms & conditions"), 7.5, left, ly, true);
        ly -= 4.8;
        for (n, lines) in &term_lines {
            // S&K boleh lanjut ke halaman berikutnya; poin tidak terpotong.
            if ly - lines.len() as f32 * 4.0 < 47.0 {
                footer(&pen);
                let (p, l) = pdf.add_page(Mm(210.0), Mm(297.0), "page");
                pen = Pen { layer: pdf.get_page(p).get_layer(l), regular: &regular, bold: &bold };
                pen.color(INK);
                pen.text(&format!("{label} {number}"), 9.0, left, 284.0, true);
                ly = 270.0;
            }
            pen.color(MUTED);
            pen.text(&format!("{n}."), 8.3, left, ly, false);
            pen.color(INK);
            for l in lines {
                pen.text(l, 8.3, left + 5.0, ly, false);
                ly -= 4.0;
            }
            ly -= 0.8;
        }
        if !note_lines.is_empty() {
            ly -= 2.2;
            pen.color(MUTED);
            pen.text(&t("Notes"), 7.5, left, ly, true);
            ly -= 4.6;
            pen.color(INK);
            for l in &note_lines {
                pen.text(l, 8.3, left, ly, false);
                ly -= 4.0;
            }
        }
        // Blok tanda tangan selalu utuh: pindah halaman bila tidak muat.
        if ly - 50.0 < 47.0 {
            footer(&pen);
            let (p, l) = pdf.add_page(Mm(210.0), Mm(297.0), "page");
            pen = Pen { layer: pdf.get_page(p).get_layer(l), regular: &regular, bold: &bold };
            pen.color(INK);
            pen.text(&format!("{label} {number}"), 9.0, left, 284.0, true);
            ly = 270.0;
        }
        let sy = ly - 6.0;
        // Customer approval (left).
        pen.color(MUTED);
        pen.text(&t("Approved by,"), 8.3, left, sy, false);
        pen.color(INK);
        pen.text(&doc.customer_name, 8.5, left, sy - 4.5, true);
        pen.color(MUTED);
        if ent {
            pen.text(&t("Name, position & company stamp"), 7.0, left, sy - 30.0, false);
        } else {
            pen.text(&t("Approved with the Agree button in the Wise Zone portal."), 7.0, left, sy - 30.0, false);
        }
        // Company (right).
        pen.right(&t("Sincerely,"), 8.3, right, sy, false);
        pen.color(INK);
        pen.right(BRAND_LEGAL, 8.5, right, sy - 4.5, true);
        pen.right(&t("Admin"), 8.3, right, sy - 26.0, true);
        pen.color(MUTED);
        pen.right(BRAND_TAGLINE, 7.0, right, sy - 30.0, false);
    } else {
        // ── Payment & notes (left), signature (right)
        let mut ly = totals_bottom - 4.0;
        let payment = head.payment_lines(ent);
        if doc.doc_type != "PO" && !payment.is_empty() {
            pen.color(MUTED);
            pen.text(&t("Payment"), 7.5, left, ly, true);
            ly -= 4.6;
            pen.color(INK);
            let mut lines: Vec<String> = payment.iter().flat_map(|l| wrap_mm(l, 8.3, 98.0)).collect();
            if ent && !head.npwp.is_empty() {
                lines.push(format!("NPWP {} {}", BRAND_LEGAL, head.npwp));
            }
            for l in lines.iter().take(8) {
                pen.text(l, 8.3, left, ly, false);
                ly -= 4.0;
            }
            pen.color(MUTED);
            pen.text(&format!("{} {}", t("Please include the document number in the transfer note and send the proof to"), head.finance_email()), 7.3, left, ly - 0.5, false);
            ly -= 7.0;
        }
        if let Some(n) = doc.notes.as_deref().filter(|n| !n.trim().is_empty()) {
            pen.color(MUTED);
            pen.text(&t("Notes"), 7.5, left, ly, true);
            ly -= 4.6;
            pen.color(INK);
            for l in wrap_mm(n, 8.3, 98.0).into_iter().take(6) {
                if ly < 34.0 {
                    break;
                }
                pen.text(&l, 8.3, left, ly, false);
                ly -= 4.0;
            }
        }

        // Signature block right-aligned to the page margin.
        let sy = totals_bottom - 6.0;
        pen.color(MUTED);
        pen.right(&t("Sincerely,"), 8.3, right, sy, false);
        pen.color(INK);
        pen.right(BRAND_LEGAL, 8.5, right, sy - 4.5, true);
        if calc::receipt_needs_stamp(ent, doc.status == "PAID", doc.total) {
            pen.frame(right - 26.0, sy - 31.0, 26.0, 20.0, 0.62);
            pen.color(MUTED);
            pen.right(&t("Stamp duty"), 6.8, right - 3.0, sy - 20.0, false);
            pen.right(&format_idr(calc::STAMP_DUTY), 6.8, right - 3.0, sy - 23.5, false);
        }
        pen.color(INK);
        pen.right(&t("Finance"), 8.3, right, sy - 40.5, true);
        pen.color(MUTED);
        pen.right(BRAND_TAGLINE, 7.0, right, sy - 44.5, false);
    }

    footer(&pen);
    pdf.save_to_bytes()
}

/// Letterhead footer as on the company KOP: offices in columns with navy separators, swoosh bottom right.
fn draw_footer(pen: &Pen, head: &Letterhead, number: &str, lang: &str) {
    draw_footer_opts(pen, head, number, lang, false);
}

/// Footer 3 kantor; `paraf` = kotak paraf Pihak I | Pihak II di kanan tanpa ornamen (MSA).
fn draw_footer_opts(pen: &Pen, head: &Letterhead, number: &str, lang: &str, paraf: bool) {
    if paraf {
        let (w, h, x, y) = (18.0_f32, 14.0_f32, 194.0_f32 - 36.0, 9.0_f32);
        pen.frame(x, y, w * 2.0, h, 0.62);
        pen.line(x + w, y, x + w, y + h, 0.62, 0.3);
        pen.color(MUTED);
        for (i, l) in ["Paraf Pihak I", "Paraf Pihak II"].iter().enumerate() {
            let tx = x + w * i as f32 + (w - width_mm(l, 5.6, false)) / 2.0;
            pen.text(l, 5.6, tx, y + h - 3.2, false);
        }
    } else {
        pen.jpeg(SWOOSH, 878, 624, 149.4, 0.0, 43.1);
    }
    let (x0, col) = (18.0_f32, 46.0_f32);
    for (i, o) in head.offices.iter().take(3).enumerate() {
        let x = x0 + col * i as f32;
        if i > 0 {
            pen.layer.set_outline_color(Color::Rgb(Rgb::new(NAVY.0, NAVY.1, NAVY.2, None)));
            pen.layer.set_outline_thickness(0.5);
            pen.layer.add_line(Line { points: vec![(Point::new(Mm(x - 2.6), Mm(27.0)), false), (Point::new(Mm(x - 2.6), Mm(7.3)), false)], is_closed: false });
        }
        pen.color(NAVY);
        pen.text(&o.label, 7.0, x, 24.5, true);
        pen.color(MUTED);
        let rows: Vec<String> = o.address.lines().flat_map(|l| wrap_mm(l, 6.6, 42.0)).collect();
        for (j, l) in rows.iter().take(4).enumerate() {
            pen.text(l, 6.6, x, 20.4 - j as f32 * 3.8, false);
        }
    }
    pen.color(MUTED);
    pen.text(&format!("{} - {}", i18n::tr_in(lang, "Generated by the Wise Zone portal"), number), 5.5, x0, 3.0, false);
}

/// Header as on the company KOP: logo (per service line) left, contacts with icons right.
fn draw_letterhead(pen: &Pen, head: &Letterhead, line: Option<&str>, email: &str, right: f32) {
    pen.logo(line, 17.5, 286.5, 16.0);
    for (i, (icon, txt)) in [(ICON_PHONE, format!("Telp. {}", head.phone)), (ICON_MAIL, email.to_string()), (ICON_WEB, head.website.clone())].iter().enumerate() {
        let ty = 282.3 - i as f32 * 4.3;
        pen.jpeg(icon, 136, 136, right - 3.4, ty - 0.95, 3.4);
        pen.color(NAVY);
        pen.right(txt, 7.6, right - 5.0, ty, false);
    }
}

// ───────────── Form documents (FAB, BA, SPK, BAA, BAST, PKS) ─────────────

/// A form-style document: key/value sections, an optional item table, terms and signature blocks.
#[derive(Default)]
pub struct FormDoc {
    pub title: String,
    pub number: String,
    pub line: Option<String>,
    /// Letterhead email (defaults to the billing address).
    pub email: Option<String>,
    pub issue_date: chrono::NaiveDate,
    pub sections: Vec<(String, Vec<(String, String)>)>,
    /// (line kind, description, quantity, unit price, amount)
    pub items: Vec<(String, String, String, i64, i64)>,
    /// (label, amount, emphasised)
    pub totals: Vec<(String, i64, bool)>,
    pub terms: Vec<String>,
    pub signers: Vec<Signer>,
    /// Blok "Kepada" (kanvas): nama PT tebal + baris alamat/NPWP.
    pub to: Option<(String, Vec<String>)>,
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

pub fn render_form(doc: &FormDoc, head: &Letterhead, lang: &str) -> Result<Vec<u8>, printpdf::Error> {
    let t = |s: &str| i18n::tr_in(lang, s);
    let fmt = |d: chrono::NaiveDate| {
        let m = i18n::tr_in(lang, MONTHS[chrono::Datelike::month0(&d) as usize]);
        format!("{:02} {} {}", chrono::Datelike::day(&d), m, chrono::Datelike::year(&d))
    };
    let (pdf, p1, l1) = PdfDocument::new(doc.number.clone(), Mm(210.0), Mm(297.0), "page");
    let regular = pdf.add_builtin_font(BuiltinFont::Helvetica)?;
    let bold = pdf.add_builtin_font(BuiltinFont::HelveticaBold)?;
    let mut pen = Pen { layer: pdf.get_page(p1).get_layer(l1), regular: &regular, bold: &bold };
    let mut pages = vec![(p1, l1)];
    let (left, right) = (16.0_f32, 194.0_f32);
    // Text may run down to the office footer (left) — the swoosh only starts below 43 mm at the right edge.
    let bottom = 36.0_f32;
    draw_letterhead(&pen, head, doc.line.as_deref(), doc.email.as_deref().unwrap_or(&head.email_billing), right);
    pen.color(INK);
    pen.right(&doc.title, 17.0, right, 260.0, true);
    pen.color(MUTED);
    pen.right(&format!("{} · {}", doc.number, fmt(doc.issue_date)), 9.0, right, 254.6, true);
    let mut y = 245.0_f32;
    // New page when the next block would run into the footer.
    macro_rules! room {
        ($need:expr) => {
            if y - $need < bottom {
                draw_footer_opts(&pen, head, &doc.number, lang, doc.paraf);
                let (p, l) = pdf.add_page(Mm(210.0), Mm(297.0), "page");
                pages.push((p, l));
                pen = Pen { layer: pdf.get_page(p).get_layer(l), regular: &regular, bold: &bold };
                draw_letterhead(&pen, head, doc.line.as_deref(), doc.email.as_deref().unwrap_or(&head.email_billing), right);
                pen.color(INK);
                pen.right(&doc.title, 17.0, right, 260.0, true);
                pen.color(MUTED);
                pen.right(&format!("{} · {}", doc.number, fmt(doc.issue_date)), 9.0, right, 254.6, true);
                y = 245.0;
            }
        };
    }
    // ── Kepada (kiri) + fakta dokumen (kanan)
    if let Some((name, lines)) = &doc.to {
        pen.color(MUTED);
        pen.text(&t("To"), 7.5, left, y, true);
        pen.color(INK);
        pen.text(name, 11.5, left, y - 5.5, true);
        let mut by = y - 10.5;
        for l in lines.iter().flat_map(|l| wrap_mm(l, 8.5, 100.0)).take(6) {
            pen.text(&l, 8.5, left, by, false);
            by -= 4.2;
        }
        let fx = 128.0;
        let mut fy = y;
        for (k, v) in &doc.facts {
            pen.color(MUTED);
            pen.text(k, 7.5, fx, fy, false);
            pen.color(INK);
            pen.right(v, 8.5, right, fy - 4.4, true);
            fy -= 10.0;
        }
        y = by.min(fy + 2.0) - 5.0;
    }
    if let Some(intro) = &doc.intro {
        for l in wrap_mm(intro, 8.6, right - left) {
            room!(5.0);
            pen.color(INK);
            pen.text(&l, 8.6, left, y, false);
            y -= 4.3;
        }
        y -= 3.0;
    }
    for (title, rows) in &doc.sections {
        room!(12.0);
        pen.color(MUTED);
        pen.text(title, 7.5, left, y, true);
        y -= 1.6;
        pen.line(left, y, right, y, RULE, 0.3);
        y -= 4.4;
        // Two columns of label/value pairs keep long forms on one page.
        let half = (right - left) / 2.0;
        let (label_w, value_w) = (30.0_f32, half - 34.0);
        for pair in rows.chunks(2) {
            let wrapped: Vec<Vec<String>> = pair.iter().map(|(_, v)| wrap_mm(if v.is_empty() { "-" } else { v }, 8.2, value_w)).collect();
            let h = wrapped.iter().map(|w| w.len()).max().unwrap_or(1) as f32 * 3.8 + 1.0;
            room!(h);
            for (col, ((k, _), lines)) in pair.iter().zip(wrapped.iter()).enumerate() {
                let x = left + col as f32 * half;
                pen.color(MUTED);
                for (i, l) in wrap_mm(k, 7.6, label_w - 1.0).iter().take(2).enumerate() {
                    pen.text(l, 7.6, x, y - i as f32 * 3.4, false);
                }
                pen.color(INK);
                for (i, l) in lines.iter().enumerate() {
                    pen.text(l, 8.2, x + label_w, y - i as f32 * 3.8, false);
                }
            }
            y -= h;
        }
        y -= 2.2;
    }
    for tb in &doc.tables {
        room!(20.0);
        if let Some(title) = &tb.title {
            pen.color(MUTED);
            pen.text(title, 7.5, left, y, true);
            y -= 5.2;
        }
        // Kolom pertama mengisi sisa lebar; kolom lain memakai lebar tetap dari kanan.
        let fixed: f32 = tb.cols.iter().skip(1).map(|c| c.1).sum();
        let mut xs = vec![(left, right - fixed - 3.0)];
        let mut x = right - fixed;
        for c in tb.cols.iter().skip(1) {
            xs.push((x, x + c.1));
            x += c.1;
        }
        let head_row = |pen: &Pen, y: f32| {
            pen.fill(left - 2.5, y - 2.6, right - left + 5.0, 7.6, TINT);
            pen.color(MUTED);
            for (i, c) in tb.cols.iter().enumerate() {
                let pad = if i > 0 { 4.0 } else { 0.0 };
                if c.2 { pen.right(&c.0, 7.5, xs[i].1, y, true) } else { pen.text(&c.0, 7.5, xs[i].0 + pad, y, true) }
            }
        };
        head_row(&pen, y);
        y -= 9.0;
        for row in &tb.rows {
            let cells: Vec<Vec<String>> = row.iter().enumerate().map(|(i, v)| wrap_mm(if v.is_empty() { "-" } else { v }, 8.4, xs.get(i).map(|x| x.1 - x.0 - 5.0).unwrap_or(30.0))).collect();
            let n = cells.iter().map(|c| c.len()).max().unwrap_or(1) as f32;
            room!(n * 4.0 + 4.0);
            pen.color(INK);
            for (i, lines) in cells.iter().enumerate() {
                let Some(&(x0, x1)) = xs.get(i) else { continue };
                let right_align = tb.cols.get(i).map(|c| c.2).unwrap_or(false);
                for (j, l) in lines.iter().enumerate() {
                    let pad = if i > 0 { 4.0 } else { 0.0 };
                    if right_align { pen.right(l, 8.4, x1, y - j as f32 * 4.0, false) } else { pen.text(l, 8.4, x0 + pad, y - j as f32 * 4.0, false) }
                }
            }
            let sep = y - (n - 1.0) * 4.0 - 2.2;
            pen.line(left - 2.5, sep, right + 2.5, sep, RULE, 0.3);
            y = sep - 4.8;
        }
        y -= 2.0;
    }
    if !doc.checklist.is_empty() {
        room!(12.0);
        pen.color(MUTED);
        pen.text(&t("Work checklist"), 7.5, left, y, true);
        y -= 5.6;
        let half = (right - left) / 2.0;
        for pair in doc.checklist.chunks(2) {
            let wrapped: Vec<Vec<String>> = pair.iter().map(|c| wrap_mm(c, 8.4, half - 9.0)).collect();
            let h = wrapped.iter().map(|w| w.len()).max().unwrap_or(1) as f32 * 4.0 + 1.6;
            room!(h);
            for (col, lines) in wrapped.iter().enumerate() {
                let x = left + col as f32 * half;
                pen.frame(x, y - 0.9, 3.4, 3.4, 0.5);
                pen.color(INK);
                for (j, l) in lines.iter().enumerate() {
                    pen.text(l, 8.4, x + 5.6, y - j as f32 * 4.0, false);
                }
            }
            y -= h;
        }
        y -= 3.0;
    }
    if doc.times {
        room!(12.0);
        let half = (right - left) / 2.0;
        for (i, label) in [t("Start time"), t("Finish time")].iter().enumerate() {
            let x = left + i as f32 * half;
            pen.color(MUTED);
            pen.text(label, 7.5, x, y, true);
            pen.color(INK);
            let v = if i == 0 { doc.time_values.0.clone() } else { doc.time_values.1.clone() };
            pen.text(&v.unwrap_or_else(|| "........ : ........ WIB".into()), 9.0, x, y - 5.6, false);
        }
        y -= 13.0;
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
    if !doc.terms.is_empty() {
        room!(12.0);
        pen.color(MUTED);
        pen.text(doc.terms_title.as_deref().unwrap_or(&t("Terms & conditions")), 7.5, left, y, true);
        y -= 4.8;
        for (n, term) in doc.terms.iter().enumerate() {
            let lines = wrap_mm(term, 8.2, right - left - 6.0);
            room!(lines.len() as f32 * 4.0 + 1.0);
            pen.color(MUTED);
            pen.text(&format!("{}.", n + 1), 8.2, left, y, false);
            pen.color(INK);
            for l in &lines {
                pen.text(l, 8.2, left + 5.0, y, false);
                y -= 4.0;
            }
            y -= 0.8;
        }
        y -= 3.0;
    }
    for (title, body) in &doc.articles {
        let lines = wrap_mm(body, 8.4, right - left);
        room!(9.0 + 4.1 * lines.len().min(3) as f32);
        pen.color(INK);
        pen.text(title, 8.8, left, y, true);
        y -= 4.8;
        for l in &lines {
            room!(4.2);
            pen.color(INK);
            pen.text(l, 8.4, left, y, false);
            y -= 4.1;
        }
        y -= 2.8;
    }
    if let Some(c) = &doc.closing {
        for l in wrap_mm(c, 8.6, right - left) {
            room!(5.0);
            pen.color(INK);
            pen.text(&l, 8.6, left, y, false);
            y -= 4.3;
        }
        y -= 2.0;
    }
    if !doc.signers.is_empty() {
        // The signature block must stay above the swoosh on the right (≥ 46 mm).
        room!(54.0);
        let sy = y - 4.0;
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
            pen.color(MUTED);
            put(&s.caption, 8.2, sy, false);
            pen.color(INK);
            put(&s.org, 8.4, sy - 4.5, true);
            if s.stamp {
                let bx = match align { 0 => anchor, 2 => anchor - 26.0, _ => anchor - 13.0 };
                pen.frame(bx, sy - 30.0, 26.0, 19.0, 0.62);
                pen.color(MUTED);
                pen.text(&t("Stamp duty"), 6.8, bx + 3.0, sy - 19.0, false);
                pen.text(&format_idr(calc::STAMP_DUTY), 6.8, bx + 3.0, sy - 22.5, false);
            }
            if let Some(img) = &s.image {
                // Fit within 46 × 18 mm above the name line.
                let h = 18.0_f32.min(46.0 * img.height as f32 / img.width as f32);
                let w = h * img.width as f32 / img.height as f32;
                let x = match align { 0 => anchor, 2 => anchor - w, _ => anchor - w / 2.0 };
                pen.raw_rgb(img, x, sy - 33.0, h);
            }
            match &s.note {
                Some(note) => {
                    pen.color(MUTED);
                    put(note, 7.0, sy - 36.0, false);
                }
                None => {
                    // Kanvas: garis lalu "Nama · Jabatan" satu baris.
                    let (lx0, lx1) = match align { 0 => (anchor, anchor + 58.0), 2 => (anchor - 58.0, anchor), _ => (anchor - 29.0, anchor + 29.0) };
                    pen.line(lx0, sy - 33.6, lx1, sy - 33.6, 0.62, 0.3);
                    pen.color(INK);
                    let name = if s.name.is_empty() { "............................".to_string() } else { s.name.clone() };
                    let line = if s.role.is_empty() { name } else { format!("{name} · {}", s.role) };
                    put(&line, 8.2, sy - 37.6, false);
                }
            }
        }
    }
    draw_footer_opts(&pen, head, &doc.number, lang, doc.paraf);
    // "Halaman X dari Y" di bawah nomor & tanggal bila lebih dari satu halaman.
    if pages.len() > 1 {
        let n = pages.len();
        for (i, (p, l)) in pages.iter().enumerate() {
            let pg = Pen { layer: pdf.get_page(*p).get_layer(*l), regular: &regular, bold: &bold };
            pg.color(MUTED);
            pg.right(&format!("{} {} {} {}", t("Page"), i + 1, t("of"), n), 8.0, right, 250.4, false);
        }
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
        "NETWORK" if has("kso") || has("kerja sama operasi") => "KSO",
        "NETWORK" if has("transit") => "TRANSIT",
        "NETWORK" => "NETWORK",
        "MANAGED" => "MANAGED",
        _ => "CLOUD",
    }
}

/// Isi bawaan template dari docs/SK_PENAWARAN.md.
pub fn sk_default(key: &str) -> Vec<String> {
    let head = match key {
        "KSO" => "## Wise Network Partnership / KSO",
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
        "KSO" => "## Wise Network Partnership / KSO",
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
