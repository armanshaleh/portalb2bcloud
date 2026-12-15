//! Server-side PDF for billing documents (letterhead, items, Coretax totals, e-Meterai box, PAID stamp).

use super::shared::{doc_items, doc_label, my_customer, BillingDoc, BillingItem, DOC_SELECT};
use crate::auth::CurrentUser;
use crate::error::{AppError, AppResult};
use crate::i18n;
use crate::render::{format_idr, BRAND_LEGAL, BRAND_NAME, BRAND_TAGLINE};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use printpdf::{BuiltinFont, Color, IndirectFontRef, Line, Mm, PdfDocument, PdfLayerReference, Point, Rgb};
use uuid::Uuid;

pub async fn billing_pdf(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let doc: BillingDoc = sqlx::query_as(&format!("{DOC_SELECT} WHERE d.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    if !user.is_staff {
        let mine = my_customer(&state.db, user.id).await?.map(|c| c.id == doc.customer_id).unwrap_or(false);
        if !mine || !matches!(doc.status.as_str(), "APPROVED" | "SENT" | "PAID") {
            return Err(AppError::NotFound);
        }
    }
    let items = doc_items(&state.db, id).await?;
    let npwp: Option<String> = sqlx::query_scalar("SELECT npwp_number FROM customers WHERE id = $1").bind(doc.customer_id).fetch_one(&state.db).await?;
    let billing_email: Option<String> =
        sqlx::query_scalar("SELECT email FROM customer_contacts WHERE customer_id = $1 AND contact_type = 'BILLING'").bind(doc.customer_id).fetch_optional(&state.db).await?;
    let lang = user.language.clone();
    let cfg = (state.cfg.company_address.clone(), state.cfg.company_npwp.clone(), state.cfg.payment_info.clone());
    let name: String = doc_number_file(&doc);
    let bytes = tokio::task::spawn_blocking(move || render(&doc, &items, npwp, billing_email, &lang, cfg))
        .await
        .map_err(|e| anyhow::anyhow!(e))?
        .map_err(|e| anyhow::anyhow!("pdf: {e}"))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (header::CONTENT_DISPOSITION, format!("inline; filename=\"{name}.pdf\"")),
            (header::CACHE_CONTROL, "private, no-store".to_string()),
        ],
        bytes,
    )
        .into_response())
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

/// Approximate Helvetica advance width (em) for right alignment.
fn width_mm(s: &str, size_pt: f32, bold: bool) -> f32 {
    let em: f32 = s
        .chars()
        .map(|c| match c {
            '0'..='9' => 0.556,
            ' ' | '.' | ',' | ':' | 'i' | 'l' | 'j' | '|' | '!' | '\'' => 0.278,
            'f' | 't' | 'r' | '/' | '(' | ')' | '-' => 0.333,
            'm' | 'w' => 0.833,
            'M' | 'W' => 0.9,
            'A'..='Z' => 0.69,
            _ => 0.53,
        })
        .sum();
    em * size_pt * 0.3528 * if bold { 1.06 } else { 1.0 }
}

fn wrap(s: &str, max_chars: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in s.split_whitespace() {
        let cur = lines.last_mut().unwrap();
        if !cur.is_empty() && cur.len() + 1 + word.len() > max_chars {
            lines.push(word.to_string());
        } else {
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
    }
    lines
}

struct Pen<'a> {
    layer: PdfLayerReference,
    regular: &'a IndirectFontRef,
    bold: &'a IndirectFontRef,
}

impl Pen<'_> {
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
    fn rect(&self, x: f32, y: f32, w: f32, h: f32, gray: f32) {
        self.layer.set_outline_color(Color::Rgb(Rgb::new(gray, gray, gray, None)));
        self.layer.set_outline_thickness(0.8);
        self.layer.add_line(Line {
            points: vec![
                (Point::new(Mm(x), Mm(y)), false),
                (Point::new(Mm(x + w), Mm(y)), false),
                (Point::new(Mm(x + w), Mm(y + h)), false),
                (Point::new(Mm(x), Mm(y + h)), false),
            ],
            is_closed: true,
        });
    }
    fn color(&self, r: f32, g: f32, b: f32) {
        self.layer.set_fill_color(Color::Rgb(Rgb::new(r, g, b, None)));
    }
}

fn render(
    doc: &BillingDoc,
    items: &[BillingItem],
    npwp: Option<String>,
    billing_email: Option<String>,
    lang: &str,
    (address, company_npwp, payment_info): (String, String, String),
) -> Result<Vec<u8>, printpdf::Error> {
    let t = |s: &str| i18n::tr_in(lang, s);
    let (pdf, p1, l1) = PdfDocument::new(doc.doc_number.clone().unwrap_or_default(), Mm(210.0), Mm(297.0), "page");
    let regular = pdf.add_builtin_font(BuiltinFont::Helvetica)?;
    let bold = pdf.add_builtin_font(BuiltinFont::HelveticaBold)?;
    let mut pen = Pen { layer: pdf.get_page(p1).get_layer(l1), regular: &regular, bold: &bold };
    let (left, right) = (18.0_f32, 192.0_f32);

    // Letterhead
    pen.color(0.12, 0.43, 0.70);
    pen.text(BRAND_NAME, 18.0, left, 278.0, true);
    pen.color(0.15, 0.2, 0.3);
    pen.text(BRAND_LEGAL, 9.5, left, 272.5, true);
    pen.text(BRAND_TAGLINE, 8.0, left, 268.5, false);
    let mut y = 264.5;
    for l in wrap(&address, 70) {
        if !l.is_empty() {
            pen.text(&l, 8.0, left, y, false);
            y -= 3.8;
        }
    }
    if !company_npwp.is_empty() {
        pen.text(&format!("NPWP {company_npwp}"), 8.0, left, y, false);
    }
    let label = doc_label(&doc.doc_type).to_uppercase();
    pen.right(&label, 20.0, right, 277.0, true);
    pen.right(doc.doc_number.as_deref().unwrap_or(""), 10.0, right, 270.5, false);
    pen.right(&format!("{}: {}", t("Status"), t(&doc.status.replace('_', " "))), 8.5, right, 265.5, false);
    pen.line(left, 256.0, right, 256.0, 0.75, 0.8);

    // Bill to & dates
    pen.text(&t("Bill to"), 8.0, left, 249.0, false);
    pen.text(&doc.customer_name, 11.0, left, 243.5, true);
    pen.text(&doc.customer_code, 8.5, left, 239.0, false);
    let mut by = 235.0;
    if let Some(n) = npwp.filter(|n| !n.is_empty()) {
        pen.text(&format!("NPWP {n}"), 8.5, left, by, false);
        by -= 4.0;
    }
    if let Some(e) = billing_email {
        pen.text(&e, 8.5, left, by, false);
    }
    let fmt = |d: chrono::NaiveDate| format!("{:02} {} {}", chrono::Datelike::day(&d), MONTHS[chrono::Datelike::month0(&d) as usize], chrono::Datelike::year(&d));
    pen.right(&t("Issue date"), 8.0, right, 249.0, false);
    pen.right(&fmt(doc.issue_date), 10.0, right, 244.0, true);
    pen.right(&t("Due date"), 8.0, right, 238.5, false);
    pen.right(&doc.due_date.map(fmt).unwrap_or_else(|| "-".into()), 10.0, right, 233.5, true);

    // Items table
    let (c_qty, c_unit, c_amt) = (128.0, 160.0, right);
    let header = |pen: &Pen, y: f32| {
        pen.line(left, y + 5.0, right, y + 5.0, 0.8, 0.5);
        pen.text(&t("Description"), 8.5, left + 1.0, y, true);
        pen.right(&t("Qty"), 8.5, c_qty, y, true);
        pen.right(&t("Unit price"), 8.5, c_unit, y, true);
        pen.right(&t("Amount"), 8.5, c_amt, y, true);
        pen.line(left, y - 2.5, right, y - 2.5, 0.8, 0.5);
    };
    let mut y = 222.0;
    header(&pen, y);
    y -= 8.0;
    for item in items {
        let desc = wrap(&ascii(&item.description), 62);
        if y - (desc.len() as f32 - 1.0) * 4.2 < 30.0 {
            let (p, l) = pdf.add_page(Mm(210.0), Mm(297.0), "page");
            pen = Pen { layer: pdf.get_page(p).get_layer(l), regular: &regular, bold: &bold };
            pen.color(0.15, 0.2, 0.3);
            pen.text(&format!("{} - {}", label, doc.doc_number.as_deref().unwrap_or("")), 9.0, left, 282.0, true);
            y = 270.0;
            header(&pen, y);
            y -= 8.0;
        }
        for (i, l) in desc.iter().enumerate() {
            pen.text(l, 9.0, left + 1.0, y - i as f32 * 4.2, false);
        }
        let qty = item.quantity.normalize().to_string();
        pen.right(&qty, 9.0, c_qty, y, false);
        pen.right(&format_idr(item.unit_price), 9.0, c_unit, y, false);
        pen.right(&format_idr(item.amount), 9.0, c_amt, y, false);
        y -= desc.len() as f32 * 4.2 + 2.6;
        pen.line(left, y + 1.6, right, y + 1.6, 0.92, 0.3);
    }

    // Totals (move to a new page when there is no room for totals + signature)
    if y < 95.0 {
        let (p, l) = pdf.add_page(Mm(210.0), Mm(297.0), "page");
        pen = Pen { layer: pdf.get_page(p).get_layer(l), regular: &regular, bold: &bold };
        pen.color(0.15, 0.2, 0.3);
        y = 270.0;
    }
    y -= 4.0;
    let tl = 128.0;
    let row = |pen: &Pen, k: &str, v: i64, strong: bool, y: &mut f32| {
        pen.text(k, if strong { 10.5 } else { 9.0 }, tl, *y, strong);
        pen.right(&format_idr(v), if strong { 10.5 } else { 9.0 }, right, *y, strong);
        *y -= if strong { 6.5 } else { 5.0 };
    };
    row(&pen, &t("Subtotal"), doc.subtotal, false, &mut y);
    if doc.customer_type == "ENT" {
        row(&pen, &t("DPP (11/12)"), doc.dpp, false, &mut y);
        row(&pen, &t("PPN 12%"), doc.vat, false, &mut y);
    }
    if doc.stamp_duty > 0 {
        row(&pen, &t("e-Meterai"), doc.stamp_duty, false, &mut y);
    }
    pen.line(tl, y + 3.2, right, y + 3.2, 0.6, 0.6);
    y -= 1.5;
    row(&pen, &t("Total"), doc.total, true, &mut y);
    let totals_bottom = y;

    if doc.status == "PAID" {
        pen.color(0.16, 0.6, 0.33);
        pen.text(&t("PAID"), 30.0, left + 4.0, totals_bottom + 14.0, true);
        pen.color(0.15, 0.2, 0.3);
    }

    // Payment info & notes (left), signature & e-Meterai (right)
    let mut ly = totals_bottom - 6.0;
    if !payment_info.is_empty() {
        pen.text(&t("Payment"), 8.5, left, ly, true);
        ly -= 4.5;
        for l in wrap(&payment_info, 60) {
            pen.text(&l, 8.5, left, ly, false);
            ly -= 4.0;
        }
        ly -= 2.0;
    }
    if let Some(n) = doc.notes.as_deref().filter(|n| !n.trim().is_empty()) {
        pen.text(&t("Notes"), 8.5, left, ly, true);
        ly -= 4.5;
        for l in wrap(&ascii(n), 60).into_iter().take(8) {
            pen.text(&l, 8.5, left, ly, false);
            ly -= 4.0;
        }
    }
    let sx = 132.0;
    let sy = totals_bottom - 8.0;
    pen.text(&t("Sincerely,"), 9.0, sx, sy, false);
    pen.text(BRAND_LEGAL, 9.0, sx, sy - 4.5, true);
    if doc.stamp_duty > 0 {
        pen.rect(sx, sy - 33.0, 30.0, 22.0, 0.55);
        pen.text("e-Meterai", 8.0, sx + 6.5, sy - 20.5, true);
        pen.text("Rp10.000", 7.5, sx + 7.5, sy - 25.0, false);
    }
    pen.line(sx, sy - 40.0, right, sy - 40.0, 0.4, 0.5);
    pen.text(&t("Authorized signature"), 8.0, sx, sy - 44.5, false);

    pen.color(0.45, 0.5, 0.6);
    pen.text(&ascii(&format!("{} - {}", t("Generated by the Wise Cloud portal"), doc.doc_number.as_deref().unwrap_or(""))), 7.0, left, 12.0, false);
    pdf.save_to_bytes()
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
