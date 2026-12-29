//! Stage 5 — procurement. Vendors and purchase orders: draft (optionally linked to a customer quotation or service
//! for margins) → approval (≤ Rp1 jt CTO, > Rp1 jt Direktur) → PDF + email to the vendor from the procurement mailbox
//! → vendor confirmation → receipt / BAST vendor → vendor invoice matched against the PO → payment recorded.
//! Every PO line is CAPEX, OPEX (optionally monthly) or HPP, feeding the cost report and project margins.

use super::billing_pdf::{pdf_response, render_form, FormDoc, Letterhead, PoSheet, Signer};
use super::shared::serve_file;
use crate::auth::{CurrentUser, Staff};
use crate::calc::{self, Line};
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::i18n;
use crate::render::{format_idr, page};
use crate::state::AppState;
use crate::storage::clean_name;
use crate::util::{audit, len_between, parse_date, parse_money, read_multipart, valid_phone};
use axum::extract::{Multipart, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Form;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use minijinja::context;
use rust_decimal::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

/// POs up to this total are approved by the CTO; above it by the Direktur.
pub const CTO_PO_LIMIT: i64 = 1_000_000;

#[derive(Serialize, sqlx::FromRow, Clone)]
pub struct Vendor {
    pub id: Uuid,
    pub vendor_code: Option<String>,
    pub name: String,
    pub npwp: Option<String>,
    pub is_pkp: bool,
    pub address: Option<String>,
    pub pic_name: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub bank_name: Option<String>,
    pub bank_account_name: Option<String>,
    pub bank_account_no: Option<String>,
    pub payment_terms_days: i16,
    pub notes: Option<String>,
    pub archived_at: Option<DateTime<Utc>>,
    pub doc_language: String,
    pub vendor_type: String,
}

const VENDOR_SQL: &str = "SELECT id, vendor_code, name, npwp, is_pkp, address, pic_name, email, phone, bank_name, bank_account_name, bank_account_no,
        payment_terms_days, notes, archived_at, doc_language, vendor_type FROM vendors";

#[derive(Serialize, sqlx::FromRow, Clone)]
pub struct Po {
    pub id: Uuid,
    pub po_number: Option<String>,
    pub vendor_id: Uuid,
    pub vendor_name: String,
    pub vendor_email: Option<String>,
    pub status: String,
    pub service_line: Option<String>,
    pub order_date: NaiveDate,
    pub delivery_date: Option<NaiveDate>,
    pub payment_terms: Option<String>,
    pub attn: Option<String>,
    pub notes: Option<String>,
    pub quotation_id: Option<Uuid>,
    pub quotation_number: Option<String>,
    pub service_id: Option<Uuid>,
    pub service_name: Option<String>,
    pub with_vat: bool,
    pub subtotal: i64,
    pub dpp: i64,
    pub vat: i64,
    pub total: i64,
    pub revision_note: Option<String>,
    pub approved_name: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    pub sent_at: Option<DateTime<Utc>>,
    pub confirmed_at: Option<DateTime<Utc>>,
    pub received_at: Option<DateTime<Utc>>,
    pub received_note: Option<String>,
    pub vendor_invoice_no: Option<String>,
    pub vendor_invoice_date: Option<NaiveDate>,
    pub vendor_invoice_amount: Option<i64>,
    pub invoice_match_note: Option<String>,
    pub paid_at: Option<NaiveDate>,
    pub paid_amount: Option<i64>,
    pub paid_ref: Option<String>,
    pub created_at: DateTime<Utc>,
    pub delivery_location: Option<String>,
    pub subscription_months: Option<i16>,
    pub po_type: String,
}

const PO_SQL: &str = "SELECT p.id, p.po_number, p.vendor_id, v.name AS vendor_name, v.email AS vendor_email, p.status, p.service_line::text AS service_line,
        p.order_date, p.delivery_date, p.payment_terms, p.attn, p.notes, p.quotation_id, q.doc_number AS quotation_number, p.service_id,
        s.service_name, p.with_vat, p.subtotal, p.dpp, p.vat, p.total, p.revision_note, p.approved_name, p.approved_at, p.sent_at,
        p.confirmed_at, p.received_at, p.received_note, p.vendor_invoice_no, p.vendor_invoice_date, p.vendor_invoice_amount,
        p.invoice_match_note, p.paid_at, p.paid_amount, p.paid_ref, p.created_at, p.delivery_location, p.subscription_months,
        CASE WHEN EXISTS (SELECT 1 FROM po_items i WHERE i.po_id = p.id AND i.item_kind = 'SERVICE') THEN 'SERVICE' ELSE 'GOODS' END AS po_type
     FROM purchase_orders p JOIN vendors v ON v.id = p.vendor_id LEFT JOIN billing_documents q ON q.id = p.quotation_id
     LEFT JOIN user_services s ON s.id = p.service_id";

#[derive(Serialize, sqlx::FromRow, Clone)]
pub struct PoItem {
    pub description: String,
    pub quantity: Decimal,
    pub unit_price: i64,
    pub amount: i64,
    pub cost_class: String,
    pub monthly: bool,
    pub item_kind: String,
    pub unit: String,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct PoFile {
    pub id: Uuid,
    pub kind: String,
    pub original_name: String,
    pub created_at: DateTime<Utc>,
    pub uploaded_by_name: Option<String>,
}

fn approver_label(total: i64) -> &'static str {
    if total > CTO_PO_LIMIT { "Administrator" } else { "C Level" }
}

/// ≤ Rp1 jt: CTO or Direktur; > Rp1 jt: Direktur only.
pub fn can_approve_po(user: &CurrentUser, total: i64) -> bool {
    user.is_superuser || (user.caps.approve && total <= CTO_PO_LIMIT)
}

async fn load(state: &AppState, id: Uuid) -> AppResult<Po> {
    sqlx::query_as(&format!("{PO_SQL} WHERE p.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)
}

async fn items(state: &AppState, id: Uuid) -> AppResult<Vec<PoItem>> {
    Ok(sqlx::query_as("SELECT description, quantity, unit_price, amount, cost_class, monthly, item_kind, unit FROM po_items WHERE po_id = $1 ORDER BY sort_order").bind(id).fetch_all(&state.db).await?)
}

async fn notify_roles(state: &AppState, roles: &[&str], title: &str, body: &str, link: &str) -> AppResult<()> {
    let roles: Vec<String> = roles.iter().map(|r| r.to_string()).collect();
    sqlx::query(
        "INSERT INTO notifications (user_id, title, body, link)
         SELECT DISTINCT user_id, $2, $3, $4 FROM user_roles WHERE role::text = ANY($1) AND account_enabled(user_id)",
    )
    .bind(&roles)
    .bind(title)
    .bind(body)
    .bind(link)
    .execute(&state.db)
    .await?;
    Ok(())
}

fn opt_clean(s: &str, max: usize) -> Option<String> {
    let v: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect();
    (!v.is_empty()).then_some(v)
}

// ───────────── Vendors ─────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct VendorForm {
    name: String,
    npwp: String,
    is_pkp: Option<String>,
    address: String,
    pic_name: String,
    email: String,
    phone: String,
    bank_name: String,
    bank_account_name: String,
    bank_account_no: String,
    payment_terms_days: String,
    notes: String,
    doc_language: String,
    vendor_type: String,
}

struct VendorInput {
    name: String,
    npwp: Option<String>,
    is_pkp: bool,
    address: Option<String>,
    pic: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    bank: Option<String>,
    bank_holder: Option<String>,
    bank_no: Option<String>,
    terms: i16,
    notes: Option<String>,
}

fn vendor_type(v: &str) -> &'static str {
    if v == "GOODS" { "GOODS" } else { "SERVICE" }
}

/// Satu PO hanya satu jenis: semua baris mengikuti jenis vendornya (barang atau jasa).
async fn check_po_type(state: &AppState, p: &ParsedPo, back: &str) -> AppResult<()> {
    let kind: Option<String> = sqlx::query_scalar("SELECT vendor_type FROM vendors WHERE id = $1").bind(p.vendor).fetch_optional(&state.db).await?;
    let kind = kind.ok_or_else(|| AppError::flash(back, "Choose a vendor."))?;
    if p.lines.iter().any(|(_, _, _, k, _)| *k != kind) {
        return Err(AppError::flash(back, "One purchase order holds goods or services only, matching the vendor type."));
    }
    Ok(())
}

fn doc_lang(v: &str) -> &'static str {
    if v == "en" { "en" } else { "id" }
}

fn vendor_input(f: &VendorForm, back: &str) -> AppResult<VendorInput> {
    let name = f.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if !len_between(&name, 2, 160) {
        return Err(AppError::flash(back, "Enter the vendor name."));
    }
    let email = f.email.trim().to_lowercase();
    if !email.is_empty() && (email.len() > 200 || !email.contains('@') || !email.rsplit('@').next().unwrap_or_default().contains('.')) {
        return Err(AppError::flash(back, "Enter a valid email address."));
    }
    let phone = f.phone.trim().to_string();
    if !phone.is_empty() && !valid_phone(&phone) {
        return Err(AppError::flash(back, "Enter a valid phone number."));
    }
    let terms: i16 = if f.payment_terms_days.trim().is_empty() { 30 } else { f.payment_terms_days.trim().parse().unwrap_or(-1) };
    if !(0..=180).contains(&terms) {
        return Err(AppError::flash(back, "Payment terms must be 0–180 days."));
    }
    let npwp = f.npwp.trim();
    if !npwp.is_empty() && crate::util::clean_npwp(npwp).is_none() {
        return Err(AppError::flash(back, "NPWP must be 15 or 16 digits."));
    }
    for (label, key, value) in [("Vendor name", "company_name", name.as_str()), ("Contact name", "billing_name", f.pic_name.as_str()), ("Address", "address", f.address.as_str())] {
        crate::util::check_field(label, key, &value.split_whitespace().collect::<Vec<_>>().join(" ")).map_err(|m| AppError::flash(back, m))?;
    }
    let address: String = f.address.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n").chars().take(400).collect();
    Ok(VendorInput {
        name,
        npwp: opt_clean(&f.npwp, 40),
        is_pkp: f.is_pkp.is_some(),
        address: (!address.is_empty()).then_some(address),
        pic: opt_clean(&f.pic_name, 120),
        email: (!email.is_empty()).then_some(email),
        phone: (!phone.is_empty()).then_some(phone),
        bank: opt_clean(&f.bank_name, 80),
        bank_holder: opt_clean(&f.bank_account_name, 120),
        bank_no: opt_clean(&f.bank_account_no, 40),
        terms,
        notes: opt_clean(&f.notes, 1000),
    })
}

pub async fn vendors(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff) -> AppResult<Response> {
    let vendors: Vec<Vendor> = sqlx::query_as(&format!("{VENDOR_SQL} ORDER BY archived_at NULLS FIRST, name")).fetch_all(&state.db).await?;
    page(&state, &headers, Some(&user), "staff/vendors.html", context! { title => "Vendors", subtitle => "Procurement", vendors, edit => None::<Vendor> }).await
}

pub async fn vendor_create(State(state): State<AppState>, Staff(user): Staff, Form(f): Form<VendorForm>) -> AppResult<Response> {
    let back = "/backend/procurement/vendors";
    let v = vendor_input(&f, back)?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO vendors (name, npwp, is_pkp, address, pic_name, email, phone, bank_name, bank_account_name, bank_account_no, payment_terms_days, notes, doc_language, vendor_type)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14) RETURNING id",
    )
    .bind(&v.name)
    .bind(&v.npwp)
    .bind(v.is_pkp)
    .bind(&v.address)
    .bind(&v.pic)
    .bind(&v.email)
    .bind(&v.phone)
    .bind(&v.bank)
    .bind(&v.bank_holder)
    .bind(&v.bank_no)
    .bind(v.terms)
    .bind(&v.notes)
    .bind(doc_lang(&f.doc_language))
    .bind(vendor_type(&f.vendor_type))
    .fetch_one(&state.db)
    .await?;
    audit(&state.db, Some(user.id), Some(&user.email), "vendor.created", "vendor", Some(id), Some(serde_json::json!({ "name": v.name }))).await?;
    Ok(redirect_ok(back, "Vendor added."))
}

pub async fn vendor_edit(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let edit: Vendor = sqlx::query_as(&format!("{VENDOR_SQL} WHERE id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let vendors: Vec<Vendor> = sqlx::query_as(&format!("{VENDOR_SQL} ORDER BY archived_at NULLS FIRST, name")).fetch_all(&state.db).await?;
    let title = edit.name.clone();
    page(&state, &headers, Some(&user), "staff/vendors.html", context! { title, subtitle => "Vendor", vendors, edit }).await
}

pub async fn vendor_update(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<VendorForm>) -> AppResult<Response> {
    let back = format!("/backend/procurement/vendors/{id}");
    let v = vendor_input(&f, &back)?;
    sqlx::query(
        "UPDATE vendors SET name=$2, npwp=$3, is_pkp=$4, address=$5, pic_name=$6, email=$7, phone=$8, bank_name=$9, bank_account_name=$10,
                bank_account_no=$11, payment_terms_days=$12, notes=$13, doc_language=$14, vendor_type=$15 WHERE id = $1",
    )
    .bind(id)
    .bind(&v.name)
    .bind(&v.npwp)
    .bind(v.is_pkp)
    .bind(&v.address)
    .bind(&v.pic)
    .bind(&v.email)
    .bind(&v.phone)
    .bind(&v.bank)
    .bind(&v.bank_holder)
    .bind(&v.bank_no)
    .bind(v.terms)
    .bind(&v.notes)
    .bind(doc_lang(&f.doc_language))
    .bind(vendor_type(&f.vendor_type))
    .execute(&state.db)
    .await?;
    audit(&state.db, Some(user.id), Some(&user.email), "vendor.updated", "vendor", Some(id), None).await?;
    Ok(redirect_ok(&back, "Saved."))
}

pub async fn vendor_archive(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    sqlx::query("UPDATE vendors SET archived_at = CASE WHEN archived_at IS NULL THEN now() END WHERE id = $1").bind(id).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "vendor.archive_toggled", "vendor", Some(id), None).await?;
    Ok(redirect_ok("/backend/procurement/vendors", "Saved."))
}

// ───────────── Purchase orders ─────────────

#[derive(Deserialize)]
pub struct ListQuery {
    status: Option<String>,
    /// GOODS atau SERVICE; kosong = semua.
    #[serde(rename = "type")]
    kind: Option<String>,
}

pub async fn list(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<ListQuery>) -> AppResult<Response> {
    let mut rows: Vec<Po> = sqlx::query_as(&format!("{PO_SQL} ORDER BY p.created_at DESC LIMIT 500")).fetch_all(&state.db).await?;
    if let Some(k @ ("GOODS" | "SERVICE")) = q.kind.as_deref() {
        rows.retain(|p| p.po_type == k);
    }
    let status = q.status.unwrap_or_else(|| "OPEN".into());
    let open = |p: &&Po| !matches!(p.status.as_str(), "PAID" | "CANCELLED");
    let counts = context! {
        open => rows.iter().filter(open).count(),
        pending => rows.iter().filter(|p| p.status == "PENDING_APPROVAL").count(),
        unpaid => rows.iter().filter(|p| p.status == "BILLED").count(),
        paid => rows.iter().filter(|p| p.status == "PAID").count(),
        all => rows.len(),
    };
    let pos: Vec<&Po> = rows
        .iter()
        .filter(|p| match status.as_str() {
            "OPEN" => open(p),
            "ALL" => true,
            s => p.status == s,
        })
        .collect();
    page(&state, &headers, Some(&user), "staff/procurement.html", context! { title => "Procurement", subtitle => "Purchase orders · vendors · costs", pos, counts, status }).await
}

async fn form_options(state: &AppState) -> AppResult<(Vec<Vendor>, Vec<serde_json::Value>, Vec<serde_json::Value>)> {
    let vendors: Vec<Vendor> = sqlx::query_as(&format!("{VENDOR_SQL} WHERE archived_at IS NULL ORDER BY name")).fetch_all(&state.db).await?;
    let quotes: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT d.id, d.doc_number, COALESCE(c.company_name, c.full_name, c.customer_code) FROM billing_documents d JOIN customers c ON c.id = d.customer_id
         WHERE d.doc_type = 'QUO' AND d.accepted_at IS NOT NULL AND d.status <> 'CANCELLED' ORDER BY d.created_at DESC LIMIT 200",
    )
    .fetch_all(&state.db)
    .await?;
    let services: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT s.id, s.service_code, s.service_name, COALESCE(c.company_name, c.full_name, c.customer_code) FROM user_services s JOIN customers c ON c.id = s.customer_id
         WHERE s.status <> 'TERMINATED' ORDER BY c.company_name, s.service_code LIMIT 500",
    )
    .fetch_all(&state.db)
    .await?;
    Ok((
        vendors,
        quotes.into_iter().map(|(id, n, c)| serde_json::json!({ "id": id, "label": format!("{n} · {c}") })).collect(),
        services.into_iter().map(|(id, code, name, c)| serde_json::json!({ "id": id, "label": format!("{code} · {name} · {c}") })).collect(),
    ))
}

pub async fn new_form(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff) -> AppResult<Response> {
    let (vendors, quotes, services) = form_options(&state).await?;
    page(&state, &headers, Some(&user), "staff/po_form.html", context! { title => "New Purchase Order", subtitle => "Starts as a draft", vendors, quotes, services, po => None::<Po>, items => Vec::<PoItem>::new() })
        .await
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct PoForm {
    vendor_id: String,
    service_line: String,
    delivery_date: String,
    payment_terms: String,
    attn: String,
    notes: String,
    quotation_id: String,
    service_id: String,
    with_vat: Option<String>,
    desc: Vec<String>,
    qty: Vec<String>,
    price: Vec<String>,
    class: Vec<String>,
    monthly: Vec<String>,
    kind: Vec<String>,
    unit: Vec<String>,
    delivery_location: String,
    subscription_months: String,
    submit: Option<String>,
}

struct ParsedPo {
    vendor: Uuid,
    line: Option<String>,
    delivery: Option<NaiveDate>,
    terms: Option<String>,
    attn: Option<String>,
    notes: Option<String>,
    quotation: Option<Uuid>,
    service: Option<Uuid>,
    with_vat: bool,
    lines: Vec<(Line, String, bool, String, String)>,
    totals: calc::Totals,
    location: Option<String>,
    months: Option<i16>,
}

fn parse_po(f: &PoForm, back: &str) -> AppResult<ParsedPo> {
    let vendor = Uuid::parse_str(f.vendor_id.trim()).map_err(|_| AppError::flash(back, "Choose a vendor."))?;
    let line = match f.service_line.as_str() {
        l @ ("CLOUD" | "NETWORK" | "MANAGED") => Some(l.to_string()),
        _ => None,
    };
    let delivery = if f.delivery_date.trim().is_empty() { None } else { Some(parse_date(&f.delivery_date).ok_or_else(|| AppError::flash(back, "Check the delivery date."))?) };
    let mut lines = Vec::new();
    for (i, desc) in f.desc.iter().enumerate() {
        let desc = desc.split_whitespace().collect::<Vec<_>>().join(" ");
        let price = f.price.get(i).map(String::as_str).unwrap_or_default();
        if desc.is_empty() && price.trim().is_empty() {
            continue;
        }
        if !len_between(&desc, 2, 300) {
            return Err(AppError::flash(back, "Each line needs a description."));
        }
        let quantity = Decimal::from_str(&f.qty.get(i).map(String::as_str).unwrap_or("1").replace(',', ".")).ok().filter(|v| *v > Decimal::ZERO && *v <= Decimal::from(100_000));
        let quantity = quantity.ok_or_else(|| AppError::flash(back, "Check the quantities."))?;
        let unit_price = parse_money(price).ok_or_else(|| AppError::flash(back, "Check the prices."))?;
        let class = match f.class.get(i).map(String::as_str) {
            Some(c @ ("CAPEX" | "OPEX" | "HPP")) => c.to_string(),
            _ => return Err(AppError::flash(back, "Choose CAPEX, OPEX or HPP for each line.")),
        };
        // Pesanan Pembelian: jenis item hanya Barang atau Jasa berlangganan (biaya awal = jasa, tidak bulanan).
        let kind = match f.kind.get(i).map(String::as_str) {
            Some("SERVICE") => "SERVICE".to_string(),
            Some("GOODS") => "GOODS".to_string(),
            _ => if class == "OPEX" { "SERVICE".to_string() } else { "GOODS".to_string() },
        };
        let monthly = kind == "SERVICE" && f.monthly.get(i).map(String::as_str) == Some("1");
        let unit = f.unit.get(i).map(|u| u.trim().chars().take(20).collect::<String>()).filter(|u| !u.is_empty()).unwrap_or_else(|| "pcs".into());
        lines.push((Line { description: desc, quantity, unit_price }, class, monthly, kind, unit));
    }
    if lines.is_empty() || lines.len() > 50 {
        return Err(AppError::flash(back, "Add at least one line."));
    }
    let with_vat = f.with_vat.is_some();
    let plain: Vec<Line> = lines.iter().map(|(l, ..)| l.clone()).collect();
    let totals = calc::compute_totals(&plain, with_vat);
    Ok(ParsedPo {
        vendor,
        line,
        delivery,
        terms: opt_clean(&f.payment_terms, 200),
        attn: opt_clean(&f.attn, 120),
        notes: f.notes.trim().chars().take(2000).collect::<String>().into(),
        quotation: Uuid::parse_str(f.quotation_id.trim()).ok(),
        service: Uuid::parse_str(f.service_id.trim()).ok(),
        with_vat,
        lines,
        totals,
        location: opt_clean(&f.delivery_location, 300),
        months: f.subscription_months.trim().parse::<i16>().ok().filter(|m| (1..=120).contains(m)),
    })
}

async fn save_items(tx: &mut sqlx::PgConnection, id: Uuid, lines: &[(Line, String, bool, String, String)], location: &Option<String>, months: Option<i16>) -> AppResult<()> {
    sqlx::query("UPDATE purchase_orders SET delivery_location = $2, subscription_months = $3 WHERE id = $1").bind(id).bind(location).bind(months).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM po_items WHERE po_id = $1").bind(id).execute(&mut *tx).await?;
    for (i, (l, class, monthly, kind, unit)) in lines.iter().enumerate() {
        sqlx::query("INSERT INTO po_items (po_id, description, quantity, unit_price, amount, cost_class, monthly, sort_order, item_kind, unit) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)")
            .bind(id)
            .bind(&l.description)
            .bind(l.quantity)
            .bind(l.unit_price)
            .bind(l.amount())
            .bind(class)
            .bind(monthly)
            .bind(i as i32)
            .bind(kind)
            .bind(unit)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

async fn after_save(state: &AppState, id: Uuid, submit: bool, user: &CurrentUser, total: i64, number: &str) -> AppResult<()> {
    if submit {
        sqlx::query("UPDATE purchase_orders SET status = 'PENDING_APPROVAL', revision_note = NULL WHERE id = $1 AND status = 'DRAFT'").bind(id).execute(&state.db).await?;
        audit(&state.db, Some(user.id), Some(&user.email), "po.submitted", "purchase_order", Some(id), Some(serde_json::json!({ "total": total }))).await?;
        let roles: &[&str] = if total > CTO_PO_LIMIT { &["direktur"] } else { &["direktur", "cto"] };
        notify_roles(state, roles, "Purchase order awaiting approval", &format!("{number} · {}", format_idr(total)), &format!("/backend/procurement/{id}")).await?;
    }
    Ok(())
}

pub async fn create(State(state): State<AppState>, Staff(user): Staff, axum_extra::extract::Form(f): axum_extra::extract::Form<PoForm>) -> AppResult<Response> {
    let back = "/backend/procurement/new";
    let p = parse_po(&f, back)?;
    check_po_type(&state, &p, back).await?;
    let mut tx = state.db.begin().await?;
    let (id, number): (Uuid, String) = sqlx::query_as(
        "INSERT INTO purchase_orders (vendor_id, service_line, delivery_date, payment_terms, attn, notes, quotation_id, service_id, with_vat, subtotal, dpp, vat, total, created_by)
         VALUES ($1, $2::service_line, $3, $4, $5, NULLIF($6, ''), $7, $8, $9, $10, $11, $12, $13, $14) RETURNING id, po_number",
    )
    .bind(p.vendor)
    .bind(&p.line)
    .bind(p.delivery)
    .bind(&p.terms)
    .bind(&p.attn)
    .bind(p.notes.clone().unwrap_or_default())
    .bind(p.quotation)
    .bind(p.service)
    .bind(p.with_vat)
    .bind(p.totals.subtotal)
    .bind(p.totals.dpp)
    .bind(p.totals.vat)
    .bind(p.totals.total)
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await?;
    save_items(&mut tx, id, &p.lines, &p.location, p.months).await?;
    audit(&mut *tx, Some(user.id), Some(&user.email), "po.created", "purchase_order", Some(id), Some(serde_json::json!({ "number": number, "total": p.totals.total }))).await?;
    tx.commit().await?;
    after_save(&state, id, f.submit.is_some(), &user, p.totals.total, &number).await?;
    Ok(redirect_ok(&format!("/backend/procurement/{id}"), if f.submit.is_some() { "Submitted for approval." } else { "Saved." }))
}

pub async fn view(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let po = load(&state, id).await?;
    let items = items(&state, id).await?;
    let files: Vec<PoFile> = sqlx::query_as(
        "SELECT f.id, f.kind, f.original_name, f.created_at, NULLIF(u.full_name, '') AS uploaded_by_name FROM po_files f LEFT JOIN users u ON u.id = f.uploaded_by WHERE f.po_id = $1 ORDER BY f.created_at",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    let can_approve = can_approve_po(&user, po.total);
    let approver = approver_label(po.total);
    let mismatch = po.vendor_invoice_amount.map(|a| a != po.total).unwrap_or(false);
    let (vendors, quotes, services) = if po.status == "DRAFT" { form_options(&state).await? } else { (Vec::new(), Vec::new(), Vec::new()) };
    let title = po.po_number.clone().unwrap_or_default();
    page(&state, &headers, Some(&user), "staff/po_view.html", context! { title, subtitle => "Purchase order", po, items, files, can_approve, approver, mismatch, vendors, quotes, services }).await
}

pub async fn update(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, axum_extra::extract::Form(f): axum_extra::extract::Form<PoForm>) -> AppResult<Response> {
    let back = format!("/backend/procurement/{id}");
    let po = load(&state, id).await?;
    if po.status != "DRAFT" {
        return Err(AppError::flash(back, "Only a draft can be changed."));
    }
    let p = parse_po(&f, &back)?;
    check_po_type(&state, &p, &back).await?;
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "UPDATE purchase_orders SET vendor_id=$2, service_line=$3::service_line, delivery_date=$4, payment_terms=$5, attn=$6, notes=NULLIF($7, ''), quotation_id=$8,
                service_id=$9, with_vat=$10, subtotal=$11, dpp=$12, vat=$13, total=$14 WHERE id = $1 AND status = 'DRAFT'",
    )
    .bind(id)
    .bind(p.vendor)
    .bind(&p.line)
    .bind(p.delivery)
    .bind(&p.terms)
    .bind(&p.attn)
    .bind(p.notes.clone().unwrap_or_default())
    .bind(p.quotation)
    .bind(p.service)
    .bind(p.with_vat)
    .bind(p.totals.subtotal)
    .bind(p.totals.dpp)
    .bind(p.totals.vat)
    .bind(p.totals.total)
    .execute(&mut *tx)
    .await?;
    save_items(&mut tx, id, &p.lines, &p.location, p.months).await?;
    audit(&mut *tx, Some(user.id), Some(&user.email), "po.updated", "purchase_order", Some(id), Some(serde_json::json!({ "total": p.totals.total }))).await?;
    tx.commit().await?;
    after_save(&state, id, f.submit.is_some(), &user, p.totals.total, &po.po_number.unwrap_or_default()).await?;
    Ok(redirect_ok(&back, if f.submit.is_some() { "Submitted for approval." } else { "Saved." }))
}

#[derive(Deserialize)]
pub struct ReviewForm {
    action: String,
    #[serde(default)]
    note: String,
}

pub async fn review(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<ReviewForm>) -> AppResult<Response> {
    let back = format!("/backend/procurement/{id}");
    let po = load(&state, id).await?;
    if po.status != "PENDING_APPROVAL" {
        return Err(AppError::flash(back, "This purchase order is not awaiting approval."));
    }
    if !can_approve_po(&user, po.total) {
        return Err(AppError::flash(back, "Purchase orders above Rp 1.000.000 are approved by the Administrator."));
    }
    let note: String = f.note.trim().chars().take(1000).collect();
    match f.action.as_str() {
        "approve" => {
            sqlx::query("UPDATE purchase_orders SET status = 'APPROVED', approved_by = $2, approved_name = NULLIF($3, ''), approved_at = now(), revision_note = NULL WHERE id = $1 AND status = 'PENDING_APPROVAL'")
                .bind(id)
                .bind(user.id)
                .bind(&user.full_name)
                .execute(&state.db)
                .await?;
            audit(&state.db, Some(user.id), Some(&user.email), "po.approved", "purchase_order", Some(id), Some(serde_json::json!({ "total": po.total }))).await?;
            Ok(redirect_ok(&back, "Approved. You can send it to the vendor."))
        }
        "reject" => {
            if note.is_empty() {
                return Err(AppError::flash(back, "Write what must be corrected."));
            }
            sqlx::query("UPDATE purchase_orders SET status = 'DRAFT', revision_note = $2 WHERE id = $1").bind(id).bind(&note).execute(&state.db).await?;
            audit(&state.db, Some(user.id), Some(&user.email), "po.returned", "purchase_order", Some(id), Some(serde_json::json!({ "note": note }))).await?;
            Ok(redirect_ok(&back, "Sent back for correction."))
        }
        _ => Err(AppError::BadRequest("action".into())),
    }
}

/// Emails the PDF to the vendor from the procurement mailbox (or marks it sent when the vendor has no email).
pub async fn send(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let back = format!("/backend/procurement/{id}");
    let po = load(&state, id).await?;
    if !matches!(po.status.as_str(), "APPROVED" | "SENT") {
        return Err(AppError::flash(back, "Send the purchase order once it is approved."));
    }
    let number = po.po_number.clone().unwrap_or_default();
    let mut emailed = false;
    if let Some(to) = po.vendor_email.clone() {
        let (pdf, file) = build_pdf(&state, &po, None).await?;
        let company = Letterhead::load(&state.db, &state.cfg).await?;
        let reply_to = company.procurement_email().to_string();
        let legal = company.legal_name();
        let subject = crate::mail::bilingual(&format!("Pesanan Pembelian {number} · {legal}"), &format!("Purchase Order {number} · {legal}"));
        // Kanvas e-po: ringkasan Nomor PO, Item, Grand Total, Tanggal Diperlukan.
        let item_names: Vec<String> = sqlx::query_scalar("SELECT description FROM po_items WHERE po_id = $1 ORDER BY sort_order").bind(po.id).fetch_all(&state.db).await.unwrap_or_default();
        let line = crate::mail::line_badge(po.service_line.as_deref());
        let mut facts = format!("| Nomor PO: {number}\n");
        if !item_names.is_empty() {
            facts.push_str(&format!("| Item: {}\n", crate::mail::one_line(&item_names.join(" + "))));
        }
        facts.push_str(&format!("| Grand Total: {}", format_idr(po.total)));
        if let Some(d) = po.delivery_date {
            facts.push_str(&format!("\n| Tanggal Diperlukan: {}", crate::mail::date_id(d)));
        }
        let finance = company.finance_email().to_string();
        let body = format!(
            "{}# Pesanan Pembelian\n\nDengan hormat, Bapak/Ibu {},\n\nBersama ini kami kirimkan pesanan pembelian dengan rincian berikut:\n\n{facts}\n\n\
             ~ Mohon cantumkan nomor PO ini pada penawaran dan faktur tagihan Anda, dan kirim kembali PO yang telah ditandatangani dalam 3 hari kerja. Kirim faktur tagihan beserta Faktur Pajak ke {finance}.",
            if line.is_empty() { String::new() } else { format!("@@ {line}\n\n") },
            crate::mail::one_line(&po.attn.clone().unwrap_or_else(|| po.vendor_name.clone())),
        );
        let mut facts_en = format!("| PO Number: {number}\n");
        if !item_names.is_empty() {
            facts_en.push_str(&format!("| Item: {}\n", crate::mail::one_line(&item_names.join(" + "))));
        }
        facts_en.push_str(&format!("| Grand Total: {}", format_idr(po.total)));
        if let Some(d) = po.delivery_date {
            facts_en.push_str(&format!("\n| Required By: {}", crate::mail::date_en(d)));
        }
        let en = format!(
            "# Purchase Order\n\nDear {},\n\nPlease find our purchase order below:\n\n{facts_en}\n\n\
             ~ Please quote this PO number on your quotation and invoice, and return the signed PO within 3 business days. Send the invoice together with the tax invoice (Faktur Pajak) to {finance}.",
            crate::mail::one_line(&po.attn.clone().unwrap_or_else(|| po.vendor_name.clone())),
        );
        let body = crate::mail::bilingual(&body, &en);
        let out = crate::mail::Outgoing {
            mailbox: Some(crate::settings::Mailbox::Procurement),
            to: &to,
            subject: &subject,
            body,
            reply_to: Some(&reply_to),
            attachment: Some((format!("{file}.pdf"), pdf, "application/pdf")),
            actor: Some((user.id, &user.email)),
            priority: 3,
        };
        emailed = crate::mail::deliver(&state, out).await.unwrap_or(false);
    }
    sqlx::query("UPDATE purchase_orders SET status = CASE WHEN status = 'APPROVED' THEN 'SENT' ELSE status END, sent_at = now() WHERE id = $1").bind(id).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "po.sent", "purchase_order", Some(id), Some(serde_json::json!({ "to": po.vendor_email, "emailed": emailed }))).await?;
    Ok(redirect_ok(&back, if emailed { "Purchase order emailed to the vendor." } else { "Marked as sent (the vendor has no email address)." }))
}

/// Saves an uploaded file of the PO flow; returns its original name.
async fn store_file(state: &AppState, id: Uuid, kind: &str, upload: &crate::storage::Upload, user: &CurrentUser, back: &str) -> AppResult<String> {
    let stored = state.storage.save(id, upload).await.map_err(|m| AppError::flash(back, m))?;
    let name = clean_name(&upload.file_name);
    sqlx::query("INSERT INTO po_files (po_id, kind, path, mime, original_name, size, uploaded_by) VALUES ($1, $2, $3, $4, $5, $6, $7)")
        .bind(id)
        .bind(kind)
        .bind(&stored.path)
        .bind(stored.kind.mime())
        .bind(&name)
        .bind(stored.size)
        .bind(user.id)
        .execute(&state.db)
        .await?;
    Ok(name)
}

/// Steps after sending: vendor confirmation, receipt (BAST vendor), vendor invoice, payment. Files are optional except
/// the vendor invoice copy; an invoice amount that differs from the PO needs an explanation.
pub async fn step(State(state): State<AppState>, Staff(user): Staff, Path((id, action)): Path<(Uuid, String)>, mp: Multipart) -> AppResult<Response> {
    let back = format!("/backend/procurement/{id}");
    let po = load(&state, id).await?;
    let f = read_multipart(mp, &back).await?;
    let file = f.file("file");
    let (from, msg): (&str, &str) = match action.as_str() {
        "confirm" => ("SENT", "Vendor confirmation recorded."),
        "receive" => ("CONFIRMED", "Receipt recorded."),
        "invoice" => ("RECEIVED", "Vendor invoice recorded."),
        "pay" => ("BILLED", "Payment recorded."),
        _ => return Err(AppError::NotFound),
    };
    if po.status != from {
        return Err(AppError::flash(back, "This step is not available yet."));
    }
    let mut detail = serde_json::json!({});
    match action.as_str() {
        "confirm" => {
            sqlx::query("UPDATE purchase_orders SET status = 'CONFIRMED', confirmed_at = now() WHERE id = $1 AND status = 'SENT'").bind(id).execute(&state.db).await?;
            if let Some(u) = file {
                detail["file"] = store_file(&state, id, "CONFIRMATION", u, &user, &back).await?.into();
            }
        }
        "receive" => {
            let note: String = f.text("note").chars().take(1000).collect();
            sqlx::query("UPDATE purchase_orders SET status = 'RECEIVED', received_at = now(), received_note = NULLIF($2, '') WHERE id = $1 AND status = 'CONFIRMED'").bind(id).bind(&note).execute(&state.db).await?;
            if let Some(u) = file {
                detail["file"] = store_file(&state, id, "RECEIPT", u, &user, &back).await?.into();
            }
        }
        "invoice" => {
            let no = f.text("invoice_no");
            let date = parse_date(&f.text("invoice_date"));
            let amount = parse_money(&f.text("amount"));
            let (Some(date), Some(amount)) = (date, amount) else { return Err(AppError::flash(back, "Fill in the invoice number, date and amount.")) };
            if !len_between(&no, 1, 80) {
                return Err(AppError::flash(back, "Fill in the invoice number, date and amount."));
            }
            let Some(u) = file else { return Err(AppError::flash(back, "Attach the vendor's invoice.")) };
            let note: String = f.text("match_note").chars().take(1000).collect();
            if amount != po.total && note.is_empty() {
                return Err(AppError::flash(back, format!("{} {} ≠ {}.", i18n::tr_in(&user.language, "The invoice does not match the purchase order. Explain the difference:"), format_idr(amount), format_idr(po.total))));
            }
            detail = serde_json::json!({ "invoice_no": no, "amount": amount, "matches": amount == po.total });
            detail["file"] = store_file(&state, id, "VENDOR_INVOICE", u, &user, &back).await?.into();
            sqlx::query(
                "UPDATE purchase_orders SET status = 'BILLED', vendor_invoice_no = $2, vendor_invoice_date = $3, vendor_invoice_amount = $4, invoice_match_note = NULLIF($5, '')
                 WHERE id = $1 AND status = 'RECEIVED'",
            )
            .bind(id)
            .bind(&no)
            .bind(date)
            .bind(amount)
            .bind(&note)
            .execute(&state.db)
            .await?;
            notify_roles(&state, &["direktur", "cto", "admin"], "Vendor invoice to pay", &format!("{} · {}", po.po_number.clone().unwrap_or_default(), format_idr(amount)), &back).await?;
        }
        _ => {
            let date = parse_date(&f.text("paid_at"));
            let amount = parse_money(&f.text("amount"));
            let (Some(date), Some(amount)) = (date, amount) else { return Err(AppError::flash(back, "Fill in the payment date and amount.")) };
            let reference: String = f.text("reference").chars().take(120).collect();
            detail = serde_json::json!({ "paid_at": date, "amount": amount, "reference": reference });
            if let Some(u) = file {
                detail["file"] = store_file(&state, id, "PAYMENT", u, &user, &back).await?.into();
            }
            sqlx::query("UPDATE purchase_orders SET status = 'PAID', paid_at = $2, paid_amount = $3, paid_ref = NULLIF($4, '') WHERE id = $1 AND status = 'BILLED'")
                .bind(id)
                .bind(date)
                .bind(amount)
                .bind(&reference)
                .execute(&state.db)
                .await?;
        }
    }
    audit(&state.db, Some(user.id), Some(&user.email), &format!("po.{action}"), "purchase_order", Some(id), Some(detail)).await?;
    Ok(redirect_ok(&back, msg))
}

pub async fn cancel(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let back = format!("/backend/procurement/{id}");
    let po = load(&state, id).await?;
    if matches!(po.status.as_str(), "PAID" | "CANCELLED") {
        return Err(AppError::flash(back, "Paid or cancelled purchase orders cannot be cancelled."));
    }
    if !matches!(po.status.as_str(), "DRAFT" | "PENDING_APPROVAL") && !can_approve_po(&user, po.total) {
        return Err(AppError::flash(back, "An approved purchase order is cancelled by its approver."));
    }
    sqlx::query("UPDATE purchase_orders SET status = 'CANCELLED' WHERE id = $1").bind(id).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "po.cancelled", "purchase_order", Some(id), Some(serde_json::json!({ "from": po.status }))).await?;
    Ok(redirect_ok(&back, "Purchase order cancelled."))
}

pub async fn file(State(state): State<AppState>, user: CurrentUser, Path((id, fid)): Path<(Uuid, Uuid)>) -> AppResult<Response> {
    if !(user.is_staff && user.caps.procurement) {
        return Err(AppError::NotFound);
    }
    let row: Option<(String, String, String)> = sqlx::query_as("SELECT path, mime, original_name FROM po_files WHERE id = $1 AND po_id = $2").bind(fid).bind(id).fetch_optional(&state.db).await?;
    let (path, mime, name) = row.ok_or(AppError::NotFound)?;
    serve_file(&state, &path, &mime, &name, true).await
}

pub async fn pdf(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    if !(user.is_staff && user.caps.procurement) {
        return Err(AppError::NotFound);
    }
    let po = load(&state, id).await?;
    let (bytes, name) = build_pdf(&state, &po, Some(&user.language)).await?;
    Ok(pdf_response(bytes, &name))
}

async fn build_pdf(state: &AppState, po: &Po, viewer: Option<&str>) -> AppResult<(Vec<u8>, String)> {
    let v: Vendor = sqlx::query_as(&format!("{VENDOR_SQL} WHERE id = $1")).bind(po.vendor_id).fetch_one(&state.db).await?;
    let lang = viewer.map(str::to_string).unwrap_or_else(|| v.doc_language.clone());
    let t = |s: &str| i18n::tr_in(&lang, s);
    let items = items(state, po.id).await?;
    let head = Letterhead::load(&state.db, &state.cfg).await?;
    let company = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
    let long_date = |d: NaiveDate| {
        const M: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        format!("{} {} {}", d.day(), t(M[d.month0() as usize]), d.year())
    };
    let has_service = items.iter().any(|i| i.item_kind == "SERVICE");
    let has_goods = items.iter().any(|i| i.item_kind == "GOODS");
    // PPN per baris; selisih pembulatan masuk baris terakhir supaya jumlahnya sama dengan PO.
    let mut vat_left = if po.with_vat { po.vat } else { 0 };
    let rows = items
        .iter()
        .enumerate()
        .map(|(n, i)| {
            let kind = if i.item_kind == "SERVICE" { if i.monthly { t("Subscription service (monthly)") } else { t("Subscription service · paid once up front") } } else { t("Goods") };
            let share = if !po.with_vat { 0 } else if n + 1 == items.len() || po.subtotal == 0 { vat_left } else { (i.amount as i128 * po.vat as i128 / po.subtotal as i128) as i64 };
            vat_left -= share;
            (i.description.clone(), kind, format!("{} {}", i.quantity.normalize(), i.unit), i.unit_price, share, i.amount + share)
        })
        .collect();
    let mut terms: Vec<(String, String)> = vec![(t("Reference"), t("Please quote this PO number on your quotation and on your invoice."))];
    if let Some(l) = po.delivery_location.clone().filter(|s| !s.is_empty()) {
        let label = match (has_goods, has_service) {
            (true, false) => "Delivery Location",
            (false, true) => "Installation Location",
            _ => "Delivery / Installation Location",
        };
        terms.push((t(label), l));
    }
    if let (true, Some(m)) = (has_service, po.subscription_months) {
        terms.push((t("Subscription Period"), format!("{} {m} {}", t("Subscription services: minimum"), t("months from activation, as quoted."))));
    }
    // Jasa dibayar sesuai kalimat penagihan (tanggal 25), jadi termin hanya dicetak untuk barang.
    if !has_service {
        terms.push((t("Payment"), po.payment_terms.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| format!("{} {} {}", t("Net"), v.payment_terms_days, t("days")))));
    }
    let mut billing = Vec::new();
    if has_service {
        billing.push(t("Please issue the invoice at the start of the current month, with payment due by the 25th of the current month."));
    }
    if has_goods {
        billing.push(t("Please issue the invoice after the goods are received."));
    }
    billing.push(format!("{} {}.", t("Send the invoice together with the tax invoice (Faktur Pajak) to"), head.finance_email()));
    terms.push((t("Invoicing"), billing.join(" ")));
    terms.push((t("Confirmation"), t("Please return this order signed within 3 working days.")));
    let cancel = match (has_goods, has_service) {
        (true, false) => "We may cancel this order if delivery passes the agreed date.",
        (false, true) => "We may cancel this order if installation passes the agreed date.",
        _ => "We may cancel this order if delivery or installation passes the agreed date.",
    };
    terms.push((t("Cancellation"), t(cancel)));
    if let Some(n) = po.notes.clone().filter(|s| !s.is_empty()) {
        terms.push((t("Notes"), n));
    }
    let mut facts = Vec::new();
    if let Some(l) = po.service_line.as_deref() {
        let name = match l { "CLOUD" => "Wise Cloud", "NETWORK" => "Wise Network", _ => "Wise Managed" };
        facts.push((t("Service Line"), name.to_string()));
    }
    if let Some(d) = po.delivery_date {
        facts.push((t("Date Required"), long_date(d)));
    }
    if !company.npwp.trim().is_empty() {
        facts.push(("NPWP".to_string(), company.npwp.trim().to_string()));
    }
    let mut to_lines: Vec<String> = v.address.clone().unwrap_or_default().lines().map(str::to_string).collect();
    to_lines.extend([v.phone.clone(), v.email.clone()].into_iter().flatten().filter(|s| !s.is_empty()));
    // Daftar bernomor "Syarat & Ketentuan" seperti penawaran.
    let mut numbered: Vec<String> = terms.iter().map(|(k, v)| format!("{k}: {v}")).collect();
    if po.with_vat {
        numbered.push(t("12% VAT is calculated on an 11/12 tax base."));
    }
    let sheet = PoSheet { rows, total: po.total };
    let approved = !matches!(po.status.as_str(), "DRAFT" | "PENDING_APPROVAL");
    let (approver_name, image) = if approved {
        let row: Option<(Option<String>, Option<String>)> =
            sqlx::query_as("SELECT p.approved_name, u.signature_path FROM purchase_orders p LEFT JOIN users u ON u.id = p.approved_by WHERE p.id = $1").bind(po.id).fetch_optional(&state.db).await?;
        let (name, path) = row.unwrap_or_default();
        let image = match path {
            Some(p) => match state.storage.read(&p).await {
                Ok(bytes) => tokio::task::spawn_blocking(move || crate::signature::decode_png(&bytes).ok()).await.ok().flatten(),
                Err(_) => None,
            },
            None => None,
        };
        (name, image)
    } else {
        (None, None)
    };
    let fdoc = FormDoc {
        title: if approved { "PURCHASE ORDER".into() } else { "PURCHASE ORDER (DRAFT)".into() },
        number: po.po_number.clone().unwrap_or_default(),
        // Logo lini seperti dokumen lain.
        line: po.service_line.clone().or_else(|| Some("NETWORK".into())),
        email: Some(head.procurement_email().to_string()),
        issue_date: po.order_date,
        to_lead: po.attn.clone().or(v.pic_name.clone()).filter(|s| !s.is_empty()),
        to: Some((v.name.clone(), to_lines)),
        facts,
        intro: Some(format!("{}\n{}", t("Dear Sir/Madam,"), t(match (has_goods, has_service) {
            (true, false) => "We hereby order the following goods with the details and terms below:",
            (false, true) => "We hereby order the following services with the details and terms below:",
            _ => "We hereby order the following goods and services with the details and terms below:",
        }))),
        po: Some(sheet),
        terms: numbered,
        signers: vec![
            Signer { caption: t("Sincerely,"), org: head.legal_name(), name: approver_name.unwrap_or_default(), role: (if po.total > CTO_PO_LIMIT { "Direktur" } else { "CTO" }).into(), stamp: false, note: None, image },
            Signer { caption: t("Approved by,"), org: v.name.clone(), name: po.attn.clone().or(v.pic_name.clone()).unwrap_or_default(), role: t("Vendor"), stamp: false, note: None, image: None },
        ],
        ..Default::default()
    };
    let lang = lang.clone();
    let bytes = tokio::task::spawn_blocking(move || render_form(&fdoc, &head, &lang)).await.map_err(|e| anyhow::anyhow!(e))?.map_err(|e| anyhow::anyhow!("pdf: {e}"))?;
    let name = super::billing_pdf::pdf_file_name(po.po_number.as_deref(), "po", &po.vendor_name);
    Ok((bytes, name))
}

// ───────────── Cost report ─────────────

#[derive(Deserialize)]
pub struct ReportQuery {
    year: Option<i32>,
}

#[derive(sqlx::FromRow)]
struct CostRow {
    order_date: NaiveDate,
    vendor: String,
    line: Option<String>,
    cost_class: String,
    amount: i64,
}

/// The cost report now lives under Reports → Costs.
pub async fn report_redirect(Query(q): Query<ReportQuery>) -> Response {
    crate::flash::redirect(&match q.year { Some(y) => format!("/backend/reports/costs?year={y}"), None => "/backend/reports/costs".into() })
}

/// CAPEX / OPEX / HPP per month, per vendor and per service line (amounts before VAT, approved POs only), the running
/// monthly OPEX commitment, and margins per customer project (quotation) and per service.
pub async fn report(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<ReportQuery>) -> AppResult<Response> {
    let year = q.year.unwrap_or_else(|| Utc::now().year()).clamp(2020, 2100);
    // Years that have purchase orders, plus this year, newest first.
    let mut years: Vec<i32> = sqlx::query_scalar("SELECT DISTINCT extract(year FROM order_date)::int FROM purchase_orders WHERE status <> 'CANCELLED'").fetch_all(&state.db).await?;
    for y in [Utc::now().year(), year] {
        if !years.contains(&y) {
            years.push(y);
        }
    }
    years.sort_unstable_by(|a, b| b.cmp(a));
    let rows: Vec<CostRow> = sqlx::query_as(
        "SELECT p.order_date, v.name AS vendor, p.service_line::text AS line, i.cost_class, i.amount
         FROM po_items i JOIN purchase_orders p ON p.id = i.po_id JOIN vendors v ON v.id = p.vendor_id
         WHERE p.status NOT IN ('DRAFT', 'PENDING_APPROVAL', 'CANCELLED') AND extract(year FROM p.order_date) = $1",
    )
    .bind(year)
    .fetch_all(&state.db)
    .await?;
    let mut months = vec![[0_i64; 3]; 12];
    let mut by_vendor: BTreeMap<String, [i64; 3]> = BTreeMap::new();
    let mut by_line: BTreeMap<String, [i64; 3]> = BTreeMap::new();
    let idx = |c: &str| match c {
        "CAPEX" => 0,
        "OPEX" => 1,
        _ => 2,
    };
    for r in &rows {
        let k = idx(&r.cost_class);
        months[r.order_date.month0() as usize][k] += r.amount;
        by_vendor.entry(r.vendor.clone()).or_default()[k] += r.amount;
        by_line.entry(r.line.clone().unwrap_or_else(|| "—".into())).or_default()[k] += r.amount;
    }
    let totals = months.iter().fold([0_i64; 3], |mut a, m| {
        for k in 0..3 {
            a[k] += m[k];
        }
        a
    });
    // Monthly OPEX commitment: monthly lines of POs that are still running (approved, not cancelled).
    let commitment: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(i.amount), 0)::bigint FROM po_items i JOIN purchase_orders p ON p.id = i.po_id
         WHERE i.monthly AND p.status NOT IN ('DRAFT', 'PENDING_APPROVAL', 'CANCELLED')",
    )
    .fetch_one(&state.db)
    .await?;
    let projects: Vec<(Uuid, String, String, i64, i64)> = sqlx::query_as(
        "SELECT q.id, q.doc_number, COALESCE(c.company_name, c.full_name, c.customer_code), q.subtotal,
                COALESCE((SELECT sum(i.amount) FROM po_items i JOIN purchase_orders p ON p.id = i.po_id
                          WHERE p.quotation_id = q.id AND i.cost_class = 'HPP' AND p.status NOT IN ('DRAFT', 'PENDING_APPROVAL', 'CANCELLED')), 0)::bigint
         FROM billing_documents q JOIN customers c ON c.id = q.customer_id
         WHERE EXISTS (SELECT 1 FROM purchase_orders p WHERE p.quotation_id = q.id AND p.status <> 'CANCELLED') ORDER BY q.created_at DESC LIMIT 100",
    )
    .fetch_all(&state.db)
    .await?;
    let services: Vec<(Uuid, String, String, i64, i64)> = sqlx::query_as(
        "SELECT s.id, s.service_code, s.service_name, s.unit_price / CASE s.billing_cycle WHEN 'QUARTERLY' THEN 3 WHEN 'ANNUALLY' THEN 12 ELSE 1 END,
                COALESCE((SELECT sum(i.amount) FROM po_items i JOIN purchase_orders p ON p.id = i.po_id
                          WHERE p.service_id = s.id AND i.monthly AND p.status NOT IN ('DRAFT', 'PENDING_APPROVAL', 'CANCELLED')), 0)::bigint
         FROM user_services s WHERE EXISTS (SELECT 1 FROM purchase_orders p WHERE p.service_id = s.id AND p.status <> 'CANCELLED') ORDER BY s.service_code LIMIT 200",
    )
    .fetch_all(&state.db)
    .await?;
    let month_rows: Vec<_> = months.iter().enumerate().map(|(i, m)| context! { month => i + 1, capex => m[0], opex => m[1], hpp => m[2], total => m[0] + m[1] + m[2] }).collect();
    let vendor_rows: Vec<_> = by_vendor.iter().map(|(k, m)| context! { name => k, capex => m[0], opex => m[1], hpp => m[2], total => m[0] + m[1] + m[2] }).collect();
    let line_rows: Vec<_> = by_line.iter().map(|(k, m)| context! { name => k, capex => m[0], opex => m[1], hpp => m[2], total => m[0] + m[1] + m[2] }).collect();
    let project_rows: Vec<_> = projects
        .iter()
        .map(|(id, n, c, rev, hpp)| context! { id, number => n, customer => c, revenue => rev, hpp, margin => rev - hpp, pct => if *rev > 0 { (rev - hpp) * 100 / rev } else { 0 } })
        .collect();
    let service_rows: Vec<_> = services.iter().map(|(id, code, name, mrc, opex)| context! { id, code, name, mrc, opex, margin => mrc - opex }).collect();
    page(
        &state,
        &headers,
        Some(&user),
        "staff/procurement_report.html",
        context! {
            title => "Reports", subtitle => "CAPEX · OPEX · HPP from purchase orders (before VAT)", report_tab => "costs", years, year, month_rows, vendor_rows, line_rows, project_rows, service_rows,
            totals => context! { capex => totals[0], opex => totals[1], hpp => totals[2], total => totals[0] + totals[1] + totals[2] }, commitment,
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    #[test]
    fn approval_limit() {
        assert_eq!(super::approver_label(1_000_000), "C Level");
        assert_eq!(super::approver_label(1_000_001), "Administrator");
    }
}
