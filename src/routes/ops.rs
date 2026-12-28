//! Staff operations: billing documents, reports & exports, tickets, network monitors.

use super::shared::*;
use super::staff::{customer_options, day_range, local_today};
use crate::auth::Staff;
use crate::calc::{self, Line};
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::render::page;
use crate::security;
use crate::settings::CompanySettings;
use crate::state::AppState;
use crate::storage::clean_name;
use crate::util::{audit, len_between, parse_date, parse_money, read_multipart};
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};
use axum::Form;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use minijinja::context;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use uuid::Uuid;

// ───────────── Billing ─────────────

#[derive(Deserialize)]
pub struct BillingQuery {
    tab: Option<String>,
    q: Option<String>,
}

pub async fn billing(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<BillingQuery>, Query(pq): Query<super::paging::PageQuery>) -> AppResult<Response> {
    // Sales see quotations only; finance sees every document.
    let scope = super::am::Scope::load(&state.db, &user).await?;
    let docs: Vec<BillingDoc> = sqlx::query_as(&format!("{DOC_SELECT} ORDER BY d.created_at DESC LIMIT 1000"))
        .fetch_all(&state.db)
        .await?
        .into_iter()
        .filter(|d: &BillingDoc| user.can_doc(&d.doc_type) && !scope.as_ref().is_some_and(|s| !s.either(d.customer_id, d.prospect_id)))
        .collect();
    let pending_proofs: std::collections::HashMap<Uuid, i64> =
        sqlx::query_as::<_, (Uuid, i64)>("SELECT document_id, count(*) FROM billing_attachments WHERE status = 'PENDING' GROUP BY document_id")
            .fetch_all(&state.db)
            .await?
            .into_iter()
            .collect();
    let tab = q.tab.unwrap_or_else(|| "all".into());
    let search = q.q.unwrap_or_default().trim().to_lowercase();
    let pending_count = docs.iter().filter(|d| d.status == "PENDING_APPROVAL").count();
    let proofs_count = docs.iter().filter(|d| pending_proofs.contains_key(&d.id)).count();
    let shown: Vec<&BillingDoc> = docs
        .iter()
        .filter(|d| match tab.as_str() {
            "pending" => d.status == "PENDING_APPROVAL",
            "rejected" => d.status == "REJECTED",
            "proofs" => pending_proofs.contains_key(&d.id),
            _ => true,
        })
        .filter(|d| {
            search.is_empty() || format!("{} {} {}", d.doc_number.clone().unwrap_or_default(), d.customer_code.clone().unwrap_or_default(), d.customer_name).to_lowercase().contains(&search)
        })
        .collect();
    let total_shown = shown.len();
    let all_count = docs.len();
    let (shown, pager) = pq.slice(shown, &[("tab", tab.as_str()), ("q", search.as_str())]);
    let labels: Vec<&str> = shown.iter().map(|d| doc_label(&d.doc_type)).collect();
    let proofs: Vec<i64> = shown.iter().map(|d| pending_proofs.get(&d.id).copied().unwrap_or(0)).collect();
    let rejected_count = docs.iter().filter(|d| d.status == "REJECTED").count();
    page(
        &state,
        &headers,
        Some(&user),
        "staff/billing.html",
        context! { title => "Billing", subtitle => "Invoices, quotations & payment proofs", shown, labels, proofs, tab, pending_count, proofs_count, rejected_count, all_count, search, pager, total_shown },
    )
    .await
}

#[derive(Deserialize)]
pub struct NewDocQuery {
    customer: Option<Uuid>,
    /// Service Inquiry yang dibuatkan SPH.
    inquiry: Option<Uuid>,
    prospect: Option<Uuid>,
    /// Layanan aktif yang diubah lewat SPH (upgrade / downgrade).
    change: Option<Uuid>,
    #[serde(rename = "type")]
    doc_type: Option<String>,
}

pub async fn billing_new(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<NewDocQuery>) -> AppResult<Response> {
    #[derive(Serialize, sqlx::FromRow)]
    struct Recipient {
        value: String,
        label: String,
        customer_type: String,
        prospect: bool,
    }
    let scope = super::am::Scope::load(&state.db, &user).await?;
    let only = scope.as_ref().map(|_| user.id);
    let mut recipients: Vec<Recipient> = sqlx::query_as(
        "SELECT 'c:' || id AS value, customer_code || ' · ' || COALESCE(company_name, full_name, customer_code) AS label, customer_type::text AS customer_type, false AS prospect
           FROM customers WHERE status = 'VERIFIED' AND archived_at IS NULL
         UNION ALL
         SELECT 'p:' || id, name || ' · ' || email, customer_type::text, true FROM prospects WHERE status IN ('OPEN', 'INVITED')
         ORDER BY prospect, label",
    )
    .fetch_all(&state.db)
    .await?;
    if let Some(s) = &scope {
        recipients.retain(|r| s.value(&r.value));
    }
    #[derive(Serialize, sqlx::FromRow)]
    struct CatalogItem {
        code: String,
        name: String,
        category: String,
        service_line: String,
        charge_type: String,
        unit_price: i64,
        setup_fee: i64,
    }
    let catalog: Vec<CatalogItem> = sqlx::query_as(
        "SELECT p.code, p.name, pc.name AS category, p.service_line::text AS service_line, p.charge_type::text AS charge_type, p.unit_price, p.setup_fee
         FROM products p JOIN product_categories pc ON pc.id = p.category_id WHERE p.is_active ORDER BY p.service_line, pc.name, p.code",
    )
    .fetch_all(&state.db)
    .await?;
    let change_services: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT s.id, c.customer_code || ' · ' || s.service_code || ' · ' || s.service_name || ' · ' || s.unit_price FROM user_services s JOIN customers c ON c.id = s.customer_id
         WHERE s.status = 'ACTIVE' AND ($1::uuid IS NULL OR c.account_manager_id = $1) ORDER BY c.customer_code, s.service_code LIMIT 500",
    )
    .bind(only)
    .fetch_all(&state.db)
    .await?;
    let change_services: Vec<_> = change_services.into_iter().map(|(id, label)| serde_json::json!({ "id": id, "label": label })).collect();
    let change_customer: Option<Uuid> = match q.change {
        Some(s) => sqlx::query_scalar("SELECT customer_id FROM user_services WHERE id = $1 AND status = 'ACTIVE'").bind(s).fetch_optional(&state.db).await?,
        None => None,
    };
    #[derive(Serialize, sqlx::FromRow)]
    struct Covered {
        id: Uuid,
        recipient: String,
        label: String,
        extra_fee: i64,
    }
    let mut coverage: Vec<Covered> = sqlx::query_as(
        "SELECT k.id, CASE WHEN COALESCE(k.customer_id, p.customer_id) IS NOT NULL THEN 'c:' || COALESCE(k.customer_id, p.customer_id) ELSE 'p:' || k.prospect_id END AS recipient,
                concat_ws(' · ', k.address, NULLIF(k.capacity, ''), to_char(k.created_at, 'DD/MM/YYYY')) AS label, k.extra_fee
         FROM coverage_checks k LEFT JOIN prospects p ON p.id = k.prospect_id
         WHERE k.result <> 'NOT_COVERED' ORDER BY k.created_at DESC LIMIT 500",
    )
    .fetch_all(&state.db)
    .await?;
    if let Some(s) = &scope {
        coverage.retain(|c| s.value(&c.recipient));
    }
    let selected = match (q.customer.or(change_customer), q.prospect) {
        (Some(c), _) => format!("c:{c}"),
        (None, Some(p)) => format!("p:{p}"),
        _ => String::new(),
    };
    let doc_type = if q.doc_type.as_deref() == Some("QUO") || change_customer.is_some() || q.prospect.is_some() || q.inquiry.is_some() || !user.caps.finance { "QUO" } else { "INV" };
    let inquiry_info: Option<(String, String)> = match q.inquiry {
        Some(i) => sqlx::query_as("SELECT service_line::text, need FROM service_inquiries WHERE id = $1 AND status = 'OPEN'").bind(i).fetch_optional(&state.db).await?,
        None => None,
    };
    let can_invoice = user.caps.finance;
    page(
        &state,
        &headers,
        Some(&user),
        "staff/billing_new.html",
        context! { title => "New Document", subtitle => "Invoice or price quotation", recipients, catalog, selected, doc_type, can_invoice, change_services, change_service_id => change_customer.and(q.change), inquiry => q.inquiry, inquiry_info, coverage },
    )
    .await
}

#[derive(Deserialize)]
pub struct NewDocForm {
    doc_type: String,
    /// `c:<customer id>` or `p:<prospect id>` (prospects: quotations only).
    #[serde(default)]
    recipient: String,
    customer_id: Option<Uuid>,
    service_line: Option<String>,
    due_date: Option<String>,
    notes: Option<String>,
    #[serde(default)]
    kind: Vec<String>,
    #[serde(default)]
    desc: Vec<String>,
    #[serde(default)]
    qty: Vec<String>,
    #[serde(default)]
    price: Vec<String>,
    /// Quotation for a change (upgrade / downgrade) of an existing service: becomes BA ke-2 when accepted.
    #[serde(default)]
    change_service_id: String,
    /// Barang dikirim kurir kami ke Jabodetabek / Jawa Barat: pelanggan boleh memilih DP 70% + 30% saat dikirim.
    own_courier: Option<String>,
    /// Lama instalasi (hari kerja) dan lama pengerjaan proyek (bulan) yang dicetak di SOF.
    #[serde(default)]
    install_days: String,
    #[serde(default)]
    work_months: String,
    /// Service Inquiry yang dijawab dengan SPH ini.
    inquiry_id: Option<Uuid>,
    /// Hasil cek coverage (wajib untuk penawaran Wise Network).
    coverage_id: Option<Uuid>,
}

/// Biaya tambahan hasil cek coverage harus masuk biaya instalasi (baris sekali bayar) penawaran.
fn check_extra_fee(lines: &[(Line, &str)], extra: i64, back: &str) -> AppResult<()> {
    let once: i64 = lines.iter().filter(|(_, k)| *k != "MRC").map(|(l, _)| l.amount()).sum();
    if once < extra {
        return Err(AppError::flash(back, "Add the additional coverage fee to the one-time installation fee."));
    }
    Ok(())
}

/// Validates line items, due date and notes shared by "new" and "revise".
/// `""` = merged / general document; otherwise one of the three Wise service lines.
fn parse_service_line(v: &Option<String>, back: &str) -> AppResult<Option<String>> {
    match v.as_deref().map(str::trim).unwrap_or("") {
        "" => Ok(None),
        l @ ("CLOUD" | "NETWORK" | "MANAGED") => Ok(Some(l.to_string())),
        _ => Err(AppError::flash(back, "Choose a service line.")),
    }
}

fn line_kind(v: Option<&String>) -> &'static str {
    match v.map(|s| s.trim()) {
        Some("MRC") => "MRC",
        Some("OTC") => "OTC",
        Some("JASA") => "JASA",
        Some("PERANGKAT") => "PERANGKAT",
        _ => "OTHER",
    }
}

/// Parsed document lines (with their line kind), due date and notes.
type ParsedDoc = (Vec<(Line, &'static str)>, Option<NaiveDate>, Option<String>);

#[allow(clippy::too_many_arguments)]
fn parse_doc_lines(
    doc_type: &str,
    kind: &[String],
    desc: &[String],
    qty: &[String],
    price: &[String],
    due_date: Option<&str>,
    notes: Option<String>,
    back: &str,
) -> AppResult<ParsedDoc> {
    let mut lines = Vec::new();
    for (i, d) in desc.iter().enumerate() {
        let d = d.trim();
        let q = qty.get(i).map(|s| s.trim()).unwrap_or("");
        let p = price.get(i).map(|s| s.trim()).unwrap_or("");
        if d.is_empty() && q.is_empty() && p.is_empty() {
            continue;
        }
        let quantity = Decimal::from_str(&q.replace(',', ".")).ok().filter(|v| *v > Decimal::ZERO && *v <= Decimal::from(100_000));
        let unit_price = if p.is_empty() { Some(0) } else { parse_money(p) };
        match (len_between(d, 1, 300), quantity, unit_price) {
            (true, Some(quantity), Some(unit_price)) => {
                lines.push((Line { description: d.to_string(), quantity: quantity.round_dp(2), unit_price }, line_kind(kind.get(i))))
            }
            _ => return Err(AppError::flash(back, format!("Line {}: needs a description, a quantity above 0 and a valid price.", i + 1))),
        }
    }
    if lines.is_empty() || lines.len() > 50 {
        return Err(AppError::flash(back, "Add between 1 and 50 line items."));
    }
    let due = match due_date.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => Some(parse_date(s).ok_or_else(|| AppError::flash(back, "Invalid due date."))?),
        None => None,
    };
    let _ = doc_type;
    let notes = notes.map(|n| n.trim().chars().take(2000).collect::<String>()).filter(|n| !n.is_empty());
    Ok((lines, due, notes))
}

async fn insert_items(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, id: Uuid, lines: &[(Line, &str)]) -> AppResult<()> {
    for (i, (l, kind)) in lines.iter().enumerate() {
        sqlx::query("INSERT INTO billing_items (document_id, description, quantity, unit_price, amount, sort_order, line_kind) VALUES ($1,$2,$3,$4,$5,$6,$7::line_kind)")
            .bind(id)
            .bind(&l.description)
            .bind(l.quantity)
            .bind(l.unit_price)
            .bind(l.amount())
            .bind(i as i32)
            .bind(kind)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// Staff create a document; it always starts PENDING_APPROVAL and totals are computed server-side.
pub async fn billing_create(State(state): State<AppState>, Staff(user): Staff, axum_extra::extract::Form(f): axum_extra::extract::Form<NewDocForm>) -> AppResult<Response> {
    let back = "/backend/billing/new";
    // Form Order is replaced by the FAB (legal documents) and the receipt is the paid invoice itself
    // (PAID mark + stamp duty above Rp10 jt). Purchase orders go to vendors and move to Procurement.
    if !matches!(f.doc_type.as_str(), "QUO" | "INV") {
        return Err(AppError::flash(back, "Choose a document type."));
    }
    if !user.can_doc(&f.doc_type) {
        return Err(AppError::flash(back, "Invoices are made by finance."));
    }
    let (customer_id, prospect_id) = match (f.recipient.split_once(':'), f.customer_id) {
        (Some(("c", id)), _) => (Uuid::parse_str(id).ok(), None),
        (Some(("p", id)), _) => (None, Uuid::parse_str(id).ok()),
        (_, Some(c)) => (Some(c), None),
        _ => (None, None),
    };
    if super::am::Scope::load(&state.db, &user).await?.is_some_and(|s| !s.either(customer_id, prospect_id)) {
        return Err(AppError::flash(back, "Choose a verified customer or an open prospect."));
    }
    let ctype: String = match (customer_id, prospect_id) {
        (Some(c), _) => sqlx::query_scalar("SELECT customer_type::text FROM customers WHERE id = $1 AND status = 'VERIFIED' AND archived_at IS NULL")
            .bind(c)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::flash(back, "Choose a verified customer."))?,
        (None, Some(p)) => {
            if f.doc_type != "QUO" {
                return Err(AppError::flash(back, "A prospect can only receive a quotation."));
            }
            sqlx::query_scalar("SELECT customer_type::text FROM prospects WHERE id = $1 AND status IN ('OPEN', 'INVITED')")
                .bind(p)
                .fetch_optional(&state.db)
                .await?
                .ok_or_else(|| AppError::flash(back, "Choose a verified customer or an open prospect."))?
        }
        _ => return Err(AppError::flash(back, "Choose a verified customer or an open prospect.")),
    };
    let service_line = parse_service_line(&f.service_line, back)?;
    let (lines, due, notes) = parse_doc_lines(&f.doc_type, &f.kind, &f.desc, &f.qty, &f.price, f.due_date.as_deref(), f.notes, back)?;
    let plain: Vec<Line> = lines.iter().map(|(l, _)| l.clone()).collect();
    one_terms_template(&state, &f.doc_type, &plain, back).await?;
    // Wise Network: penawaran hanya untuk lokasi yang sudah dicek dan tercover (perubahan layanan yang berjalan dikecualikan).
    let coverage_id = if f.doc_type == "QUO" && service_line.as_deref() == Some("NETWORK") && f.change_service_id.is_empty() {
        let extra: Option<i64> = sqlx::query_scalar(
            "SELECT extra_fee FROM coverage_checks WHERE id = $1 AND result <> 'NOT_COVERED'
               AND (prospect_id = $2 OR customer_id = $3 OR prospect_id IN (SELECT id FROM prospects WHERE customer_id = $3))",
        )
        .bind(f.coverage_id)
        .bind(prospect_id)
        .bind(customer_id)
        .fetch_optional(&state.db)
        .await?;
        let Some(extra) = extra else { return Err(AppError::flash(back, "Do a coverage check first and choose a covered location.")) };
        check_extra_fee(&lines, extra, back)?;
        f.coverage_id
    } else {
        None
    };
    let t = kso_totals(&state, service_line.as_deref(), &lines, ctype == "ENT").await?;
    let mut tx = state.db.begin().await?;
    let issue = local_today(&state);
    // Invoices default to the service line's payment term (Cloud 7, Network 14, Managed 21, merged 7 days).
    let due = match (due, f.doc_type.as_str()) {
        (None, "INV") => Some(issue + chrono::Duration::days(CompanySettings::load(&state.db, &state.cfg).await?.due_days(service_line.as_deref()))),
        // Semua penawaran berlaku 14 hari sejak terbit.
        (_, "QUO") => Some(issue + chrono::Duration::days(super::sales::QUOTE_VALID_DAYS)),
        (d, _) => d,
    };
    let (id, number): (Uuid, String) = sqlx::query_as(
        "INSERT INTO billing_documents (doc_type, customer_id, issue_date, due_date, notes, created_by, subtotal, dpp, vat, stamp_duty, total, service_line, prospect_id)
         VALUES ($1::billing_doc_type, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::service_line, $13) RETURNING id, doc_number",
    )
    .bind(&f.doc_type)
    .bind(customer_id)
    .bind(issue)
    .bind(due)
    .bind(notes)
    .bind(user.id)
    .bind(t.subtotal)
    .bind(t.dpp)
    .bind(t.vat)
    .bind(t.stamp_duty)
    .bind(t.total)
    .bind(service_line.as_deref())
    .bind(prospect_id)
    .fetch_one(&mut *tx)
    .await?;
    insert_items(&mut tx, id, &lines).await?;
    if let Some(k) = coverage_id {
        sqlx::query("UPDATE billing_documents SET coverage_id = $2 WHERE id = $1").bind(id).bind(k).execute(&mut *tx).await?;
    }
    if f.doc_type == "QUO" {
        let days = bounded(&f.install_days, 365, "Installation time must be 1 to 365 working days.", "/backend/billing/new")?;
        let months = bounded(&f.work_months, 36, "Project duration must be 1 to 36 months.", "/backend/billing/new")?;
        sqlx::query("UPDATE billing_documents SET install_days = $2, work_months = $3 WHERE id = $1").bind(id).bind(days).bind(months).execute(&mut *tx).await?;
        sqlx::query("UPDATE billing_documents SET dp70_allowed = $2 WHERE id = $1").bind(id).bind(f.own_courier.is_some()).execute(&mut *tx).await?;
    }
    if let (Ok(svc), "QUO", Some(c)) = (Uuid::parse_str(f.change_service_id.trim()), f.doc_type.as_str(), customer_id) {
        sqlx::query("UPDATE billing_documents SET change_service_id = $2 WHERE id = $1 AND EXISTS (SELECT 1 FROM user_services WHERE id = $2 AND customer_id = $3 AND status = 'ACTIVE')")
            .bind(id)
            .bind(svc)
            .bind(c)
            .execute(&mut *tx)
            .await?;
    }
    audit(&mut *tx, Some(user.id), Some(&user.email), "billing.create", "billing_document", Some(id), Some(serde_json::json!({ "doc_number": number, "total": t.total }))).await?;
    tx.commit().await?;
    // Service Inquiry: tautkan SPH dan beri tahu pelanggan.
    if let (Some(inq), "QUO") = (f.inquiry_id, f.doc_type.as_str()) {
        let owner: Option<Option<Uuid>> = sqlx::query_scalar(
            "UPDATE service_inquiries i SET status = 'QUOTED', quotation_id = $2, reviewed_by = $3, reviewed_at = now()
             FROM customers c WHERE i.id = $1 AND i.status = 'OPEN' AND c.id = i.customer_id RETURNING c.user_id",
        )
        .bind(inq)
        .bind(id)
        .bind(user.id)
        .fetch_optional(&state.db)
        .await?;
        if let Some(Some(owner)) = owner {
            sqlx::query("INSERT INTO notifications (user_id, title, body, link) VALUES ($1, 'Quotation prepared for your inquiry', $2, '/user/orders?tab=inquiry')")
                .bind(owner)
                .bind(&number)
                .execute(&state.db)
                .await?;
        }
    }
    Ok(redirect_ok(&format!("/backend/billing/{id}"), &format!("{number} created · awaiting approval")))
}

pub async fn billing_doc(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let doc: BillingDoc = sqlx::query_as(&format!("{DOC_SELECT} WHERE d.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    if !user.can_doc(&doc.doc_type) {
        return Err(AppError::NotFound);
    }
    let items = doc_items(&state.db, id).await?;
    let attachments = doc_attachments(&state.db, id).await?;
    let label = doc_label(&doc.doc_type);
    let tax = tax_invoice(&state.db, id).await?;
    let can_tax = user.caps.finance && takes_tax_invoice(&doc);
    let can_approve = super::sales::can_approve(&user, &doc.doc_type, doc.total);
    let approver = if doc.doc_type == "QUO" && doc.total < super::sales::QUOTE_DIREKTUR_THRESHOLD { "C Level or Administrator" } else { "Administrator" };
    let valid_until = super::sales::valid_until(&doc);
    let options = super::docs::payment_options(&state, id, doc.service_line.as_deref(), doc.dp70_allowed).await?;
    let service_docs: Vec<(Uuid, String, Option<String>, String)> =
        sqlx::query_as("SELECT id, doc_kind, doc_number, status FROM service_docs WHERE quotation_id = $1 AND status <> 'CANCELLED' ORDER BY created_at").bind(id).fetch_all(&state.db).await?;
    page(
        &state,
        &headers,
        Some(&user),
        "billing_doc.html",
        context! { title => doc.doc_number.clone().unwrap_or_else(|| label.to_string()), subtitle => format!("{} {} · {}", doc.customer_name, doc.customer_code.clone().unwrap_or_default(), doc.issue_date.format("%d/%m/%Y")), doc, items, attachments, label, can_upload => false, back => "/backend/billing", staff => true,
                   can_approve, approver, valid_until, service_docs, tax, can_tax, options },
    )
    .await
}

/// Faktur pajak hanya untuk faktur tagihan berfaktur (ada PPN) yang sudah lunas.
fn takes_tax_invoice(doc: &BillingDoc) -> bool {
    doc.doc_type == "INV" && doc.status == "PAID" && doc.customer_type == "ENT" && doc.vat > 0 && doc.customer_id.is_some()
}

/// Unggah (atau ganti) faktur pajak; dikirim ke kontak Keuangan pelanggan dari mailbox Finance.
pub async fn upload_tax_invoice(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, mp: Multipart) -> AppResult<Response> {
    let back = format!("/backend/billing/{id}");
    let doc: BillingDoc = sqlx::query_as(&format!("{DOC_SELECT} WHERE d.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    if !user.caps.finance {
        return Err(AppError::flash(back, "Only finance can upload the tax invoice."));
    }
    if !takes_tax_invoice(&doc) {
        return Err(AppError::flash(back, "A tax invoice is only for paid invoices with PPN."));
    }
    let f = read_multipart(mp, &back).await?;
    let nsfp = f.text("nsfp").trim().to_string();
    if nsfp.is_empty() || nsfp.chars().count() > 40 {
        return Err(AppError::flash(back, "Fill in the tax invoice serial number."));
    }
    let Some(file) = f.file("file") else { return Err(AppError::flash(back, "Choose the tax invoice PDF.")) };
    if !file.file_name.to_ascii_lowercase().ends_with(".pdf") {
        return Err(AppError::flash(back, "The tax invoice must be a PDF."));
    }
    let stored = state.storage.save(user.id, file).await.map_err(|m| AppError::flash(&back, m))?;
    let old: Option<String> = sqlx::query_scalar("SELECT storage_path FROM tax_invoices WHERE document_id = $1").bind(id).fetch_optional(&state.db).await?;
    let res = sqlx::query(
        "INSERT INTO tax_invoices (document_id, nsfp, storage_path, original_name, file_size, uploaded_by) VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (document_id) DO UPDATE SET nsfp = $2, storage_path = $3, original_name = $4, file_size = $5, uploaded_by = $6, created_at = now()",
    )
    .bind(id)
    .bind(&nsfp)
    .bind(&stored.path)
    .bind(clean_name(&file.file_name))
    .bind(stored.size)
    .bind(user.id)
    .execute(&state.db)
    .await;
    if let Err(e) = res {
        state.storage.remove(&stored.path).await;
        return Err(e.into());
    }
    if let Some(p) = old {
        state.storage.remove(&p).await;
    }
    audit(&state.db, Some(user.id), Some(&user.email), "billing.tax_invoice", "billing_document", Some(id), Some(serde_json::json!({ "nsfp": nsfp }))).await?;
    let sent = match super::doc_mail::tax_invoice(&state, id, &nsfp, file.bytes.clone(), Some((user.id, &user.email))).await {
        Ok(sent) => sent,
        Err(e) => {
            tracing::warn!(error = %e, %id, "tax invoice email not queued");
            false
        }
    };
    Ok(redirect_ok(&back, if sent { "Tax invoice saved and queued for email." } else { "Tax invoice saved, but no email was queued. Check the finance contact and SMTP." }))
}

#[derive(Deserialize)]
pub struct TransitionForm {
    action: String,
    note: Option<String>,
    #[serde(default)]
    confirm: Option<String>,
}

/// Approve/reject = superuser only. Send/paid/cancel = staff, only after approval.
pub async fn billing_transition(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<TransitionForm>) -> AppResult<Response> {
    let back = format!("/backend/billing/{id}");
    let (status, doc_type, total): (String, String, i64) = sqlx::query_as("SELECT status::text, doc_type::text, total FROM billing_documents WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;
    let note: String = f.note.unwrap_or_default().trim().chars().take(1000).collect();
    match f.action.as_str() {
        "approve" | "reject" => {
            // Quotations below Rp10 jt: CTO (manager) or Direktur; everything else: Direktur (superuser).
            if !super::sales::can_approve(&user, &doc_type, total) {
                return Err(AppError::flash(back, "Only the Administrator can approve this document."));
            }
            if status != "PENDING_APPROVAL" && !(f.action == "approve" && status == "REJECTED") {
                return Err(AppError::flash(back, "Document is not awaiting approval."));
            }
            if f.action == "reject" && note.is_empty() {
                return Err(AppError::flash(back, "Write a revision note for the creator."));
            }
        }
        "send" if status != "APPROVED" => return Err(AppError::flash(back, "Only approved documents can be sent.")),
        "mark_paid" if status != "APPROVED" && status != "SENT" => return Err(AppError::flash(back, "Document must be approved first.")),
        "cancel" if status == "PAID" || status == "CANCELLED" => return Err(AppError::flash(back, "Paid or cancelled documents cannot be cancelled.")),
        "cancel" if doc_type == "QUO" => {
            // Batalkan SPH: ketik nomor urut (4 digit terakhir nomor penawaran).
            let number: Option<String> = sqlx::query_scalar("SELECT doc_number FROM billing_documents WHERE id = $1").bind(id).fetch_one(&state.db).await?;
            if let Some(n) = number {
                let seq: String = n.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
                if f.confirm.as_deref().map(str::trim) != Some(seq.as_str()) {
                    return Err(AppError::flash(back, format!("Type {seq} to confirm cancelling the quotation.")));
                }
            }
        }
        "send" | "mark_paid" | "cancel" => {}
        _ => return Err(AppError::BadRequest("Unknown action".into())),
    }
    let mut tx = state.db.begin().await?;
    let q = match f.action.as_str() {
        "approve" => sqlx::query("UPDATE billing_documents SET status = 'APPROVED', approved_by = $3, approved_at = now(), revision_note = NULL WHERE id = $1 AND status::text = $2")
            .bind(id).bind(&status).bind(user.id),
        "reject" => sqlx::query("UPDATE billing_documents SET status = 'REJECTED', revision_note = $3 WHERE id = $1 AND status::text = $2")
            .bind(id).bind(&status).bind(&note),
        "send" => sqlx::query("UPDATE billing_documents SET status = 'SENT' WHERE id = $1 AND status::text = $2").bind(id).bind(&status),
        "mark_paid" => sqlx::query("UPDATE billing_documents SET status = 'PAID', paid_at = now() WHERE id = $1 AND status::text = $2").bind(id).bind(&status),
        _ => sqlx::query("UPDATE billing_documents SET status = 'CANCELLED' WHERE id = $1 AND status::text = $2").bind(id).bind(&status),
    };
    let res = q.execute(&mut *tx).await?;
    if res.rows_affected() != 1 {
        return Err(AppError::flash(back, "Document changed; refresh before trying again."));
    }
    let details = (!note.is_empty()).then(|| serde_json::json!({ "note": note }));
    audit(&mut *tx, Some(user.id), Some(&user.email), &format!("billing.{}", f.action), "billing_document", Some(id), details).await?;
    tx.commit().await?;
    // Kanvas e-inv / e-paid: faktur tagihan terbit dan pembayaran diterima dikirim ke pelanggan.
    if doc_type == "INV" {
        match f.action.as_str() {
            "approve" => super::doc_mail::after_issue(&state, id, Some((user.id, &user.email))).await,
            "mark_paid" => super::doc_mail::after_paid(&state, id, Some((user.id, &user.email))).await,
            _ => {}
        }
    }
    Ok(redirect_ok(&back, "Document updated."))
}

// ───────────── Revise a document awaiting approval or rejected ─────────────

pub async fn billing_edit(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let doc: BillingDoc = sqlx::query_as(&format!("{DOC_SELECT} WHERE d.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    if !user.can_doc(&doc.doc_type) {
        return Err(AppError::NotFound);
    }
    if doc.status != "PENDING_APPROVAL" && doc.status != "REJECTED" {
        return Err(AppError::flash(format!("/backend/billing/{id}"), "Only documents awaiting approval or rejected can be revised."));
    }
    let items = doc_items(&state.db, id).await?;
    let label = doc_label(&doc.doc_type);
    page(
        &state,
        &headers,
        Some(&user),
        "staff/billing_edit.html",
        context! { title => format!("Revise {}", doc.doc_number.clone().unwrap_or_default()), subtitle => format!("{label} · {}", doc.customer_name), doc, items, label },
    )
    .await
}

#[derive(Deserialize)]
pub struct EditDocForm {
    service_line: Option<String>,
    due_date: Option<String>,
    notes: Option<String>,
    #[serde(default)]
    kind: Vec<String>,
    #[serde(default)]
    desc: Vec<String>,
    #[serde(default)]
    qty: Vec<String>,
    #[serde(default)]
    price: Vec<String>,
    own_courier: Option<String>,
    #[serde(default)]
    install_days: String,
    #[serde(default)]
    work_months: String,
}

fn bounded(v: &str, max: i16, msg: &'static str, back: &str) -> AppResult<Option<i16>> {
    match v.trim() {
        "" => Ok(None),
        v => v.parse::<i16>().ok().filter(|n| (1..=max).contains(n)).map(Some).ok_or_else(|| AppError::flash(back, msg)),
    }
}

/// Replaces items, recomputes totals server-side and sends the document back for approval.
/// The document number stays the same.
pub async fn billing_update(
    State(state): State<AppState>,
    Staff(user): Staff,
    Path(id): Path<Uuid>,
    axum_extra::extract::Form(f): axum_extra::extract::Form<EditDocForm>,
) -> AppResult<Response> {
    let back = format!("/backend/billing/{id}/edit");
    let mut tx = state.db.begin().await?;
    let row: Option<(String, String, String, i64)> = sqlx::query_as(
        "SELECT d.status::text, d.doc_type::text, COALESCE(c.customer_type, p.customer_type)::text, d.total
         FROM billing_documents d LEFT JOIN customers c ON c.id = d.customer_id LEFT JOIN prospects p ON p.id = d.prospect_id
         WHERE d.id = $1 FOR UPDATE OF d",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (status, doc_type, ctype, old_total) = row.ok_or(AppError::NotFound)?;
    if !user.can_doc(&doc_type) {
        return Err(AppError::NotFound);
    }
    if status != "PENDING_APPROVAL" && status != "REJECTED" {
        return Err(AppError::flash(format!("/backend/billing/{id}"), "Document changed; only documents awaiting approval or rejected can be revised."));
    }
    let service_line = parse_service_line(&f.service_line, &back)?;
    let (lines, due, notes) = parse_doc_lines(&doc_type, &f.kind, &f.desc, &f.qty, &f.price, f.due_date.as_deref(), f.notes, &back)?;
    let due = match (due, doc_type.as_str()) {
        (None, "INV") => Some(local_today(&state) + chrono::Duration::days(CompanySettings::load(&state.db, &state.cfg).await?.due_days(service_line.as_deref()))),
        (d, _) => d,
    };
    let plain: Vec<Line> = lines.iter().map(|(l, _)| l.clone()).collect();
    one_terms_template(&state, &doc_type, &plain, &back).await?;
    let t = kso_totals(&state, service_line.as_deref(), &lines, ctype == "ENT").await?;
    let extra: Option<i64> = sqlx::query_scalar("SELECT k.extra_fee FROM billing_documents d JOIN coverage_checks k ON k.id = d.coverage_id WHERE d.id = $1").bind(id).fetch_optional(&mut *tx).await?;
    if let Some(extra) = extra {
        check_extra_fee(&lines, extra, &back)?;
    }
    sqlx::query("DELETE FROM billing_items WHERE document_id = $1").bind(id).execute(&mut *tx).await?;
    insert_items(&mut tx, id, &lines).await?;
    sqlx::query(
        "UPDATE billing_documents SET due_date = CASE WHEN doc_type::text = 'QUO' THEN issue_date + 14 ELSE $2 END, notes = $3, subtotal = $4, dpp = $5, vat = $6, stamp_duty = $7, total = $8,
                status = 'PENDING_APPROVAL', revision_note = NULL, approved_by = NULL, approved_at = NULL, service_line = $9::service_line WHERE id = $1",
    )
    .bind(id)
    .bind(due)
    .bind(notes)
    .bind(t.subtotal)
    .bind(t.dpp)
    .bind(t.vat)
    .bind(t.stamp_duty)
    .bind(t.total)
    .bind(service_line.as_deref())
    .execute(&mut *tx)
    .await?;
    let days = bounded(&f.install_days, 365, "Installation time must be 1 to 365 working days.", &format!("/backend/billing/{id}/edit"))?;
    let months = bounded(&f.work_months, 36, "Project duration must be 1 to 36 months.", &format!("/backend/billing/{id}/edit"))?;
    sqlx::query("UPDATE billing_documents SET install_days = $2, work_months = $3 WHERE id = $1 AND doc_type = 'QUO'").bind(id).bind(days).bind(months).execute(&mut *tx).await?;
    sqlx::query("UPDATE billing_documents SET dp70_allowed = $2 WHERE id = $1 AND doc_type = 'QUO'").bind(id).bind(f.own_courier.is_some()).execute(&mut *tx).await?;
    audit(&mut *tx, Some(user.id), Some(&user.email), "billing.revise", "billing_document", Some(id), Some(serde_json::json!({ "from": status, "old_total": old_total, "new_total": t.total }))).await?;
    tx.commit().await?;
    Ok(redirect_ok(&format!("/backend/billing/{id}"), "Document revised and sent back for approval."))
}

// ───────────── Payment proof review ─────────────

#[derive(Deserialize)]
pub struct ReviewAttachmentForm {
    action: String,
    note: Option<String>,
    mark_paid: Option<String>,
}

/// Staff accept or reject a customer's payment document; accepting a transfer proof can mark the invoice paid
/// in the same transaction.
pub async fn review_attachment(
    State(state): State<AppState>,
    Staff(user): Staff,
    Path((id, aid)): Path<(Uuid, Uuid)>,
    Form(f): Form<ReviewAttachmentForm>,
) -> AppResult<Response> {
    let back = format!("/backend/billing/{id}");
    let doc_type: String = sqlx::query_scalar("SELECT doc_type::text FROM billing_documents WHERE id = $1").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    if !user.can_doc(&doc_type) {
        return Err(AppError::NotFound);
    }
    let note: String = f.note.unwrap_or_default().trim().chars().take(500).collect();
    let verify = match f.action.as_str() {
        "verify" => true,
        "reject" => {
            if note.is_empty() {
                return Err(AppError::flash(back, "Tell the customer why the document is rejected."));
            }
            false
        }
        _ => return Err(AppError::BadRequest("Unknown action".into())),
    };
    let mut tx = state.db.begin().await?;
    let kind: Option<String> = sqlx::query_scalar("SELECT kind::text FROM billing_attachments WHERE id = $1 AND document_id = $2 AND status = 'PENDING' FOR UPDATE")
        .bind(aid)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(kind) = kind else { return Err(AppError::flash(back, "This attachment was already reviewed.")) };
    sqlx::query("UPDATE billing_attachments SET status = $2::legal_doc_status, review_note = NULLIF($3, ''), reviewed_by = $4, reviewed_at = now() WHERE id = $1")
        .bind(aid)
        .bind(if verify { "VERIFIED" } else { "REJECTED" })
        .bind(&note)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    let mut paid = false;
    if verify && f.mark_paid.is_some() && kind == "PROOF_OF_TRANSFER" {
        let res = sqlx::query("UPDATE billing_documents SET status = 'PAID', paid_at = now() WHERE id = $1 AND status IN ('APPROVED','SENT')").bind(id).execute(&mut *tx).await?;
        paid = res.rows_affected() == 1;
        if paid {
            audit(&mut *tx, Some(user.id), Some(&user.email), "billing.mark_paid", "billing_document", Some(id), Some(serde_json::json!({ "via_attachment": aid }))).await?;
        }
    }
    audit(
        &mut *tx,
        Some(user.id),
        Some(&user.email),
        if verify { "attachment.verify" } else { "attachment.reject" },
        "billing_attachment",
        Some(aid),
        Some(serde_json::json!({ "document": id, "note": note })),
    )
    .await?;
    tx.commit().await?;
    if paid {
        super::doc_mail::after_paid(&state, id, Some((user.id, &user.email))).await;
    }
    let msg = match (verify, paid) {
        (true, true) => "Payment accepted and the invoice is marked as paid.",
        (true, false) => "Document accepted.",
        _ => "Document rejected; the customer has been notified.",
    };
    Ok(redirect_ok(&back, msg))
}

/// Superuser runs recurring invoicing immediately (it also runs every hour in the background).
pub async fn run_recurring_now(State(state): State<AppState>, Staff(user): Staff) -> AppResult<Response> {
    if !user.caps.finance {
        return Err(AppError::flash("/backend/billing", "Recurring billing is run by finance."));
    }
    let n = super::jobs::run_recurring(&state).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "billing.recurring_run", "billing_document", None, Some(serde_json::json!({ "created": n }))).await?;
    Ok(redirect_ok("/backend/billing?tab=pending", &format!("Recurring billing created {n} invoice(s) awaiting approval.")))
}

fn csv_escape(v: &str) -> String {
    // Also neutralise spreadsheet formula injection (=, +, -, @ at the start of a cell).
    let v = if v.starts_with(['=', '+', '-', '@']) { format!("'{v}") } else { v.to_string() };
    format!("\"{}\"", v.replace('"', "\"\""))
}

/// Coretax-ready CSV of approved/sent/paid invoices (DPP 11/12, PPN 12%).
pub async fn coretax_csv(State(state): State<AppState>, Staff(user): Staff) -> AppResult<Response> {
    if !user.caps.finance {
        return Err(AppError::flash("/backend/billing", "The Coretax export is for finance."));
    }
    let docs: Vec<BillingDoc> =
        sqlx::query_as(&format!("{DOC_SELECT} WHERE d.doc_type = 'INV' AND d.status IN ('APPROVED','SENT','PAID') ORDER BY d.issue_date, d.doc_number")).fetch_all(&state.db).await?;
    let mut out = String::from("doc_number,issue_date,customer_code,customer_type,customer_name,subtotal,dpp,ppn,e_meterai,total,status\n");
    for d in &docs {
        let cells = [
            d.doc_number.clone().unwrap_or_default(),
            d.issue_date.to_string(),
            d.customer_code.clone().unwrap_or_default(),
            d.customer_type.clone(),
            d.customer_name.clone(),
            d.subtotal.to_string(),
            d.dpp.to_string(),
            d.vat.to_string(),
            d.stamp_duty.to_string(),
            d.total.to_string(),
            d.status.clone(),
        ];
        out.push_str(&cells.iter().map(|c| csv_escape(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    audit(&state.db, Some(user.id), Some(&user.email), "export.coretax", "billing_document", None, Some(serde_json::json!({ "rows": docs.len() }))).await?;
    let name = format!("coretax-{}.csv", local_today(&state));
    Ok(([(header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\""))], out).into_response())
}

// ───────────── Reports ─────────────

#[derive(Deserialize)]
pub struct RangeQuery {
    from: Option<String>,
    to: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
struct ReportDoc {
    doc_number: Option<String>,
    doc_type: String,
    status: String,
    subtotal: i64,
    dpp: i64,
    vat: i64,
    stamp_duty: i64,
    total: i64,
    due_date: Option<NaiveDate>,
    created_at: DateTime<Utc>,
    customer_code: String,
    customer_name: String,
}

fn range(state: &AppState, q: &RangeQuery) -> (NaiveDate, NaiveDate) {
    let today = local_today(state);
    let from = q.from.as_deref().and_then(parse_date).unwrap_or_else(|| today.with_day(1).unwrap());
    let to = q.to.as_deref().and_then(parse_date).unwrap_or(today);
    (from, to.max(from))
}

async fn report_docs(state: &AppState, from: NaiveDate, to: NaiveDate) -> AppResult<Vec<ReportDoc>> {
    let (start, end) = day_range(state, from, to);
    Ok(sqlx::query_as(
        "SELECT d.doc_number, d.doc_type::text AS doc_type, d.status::text AS status, d.subtotal, d.dpp, d.vat, d.stamp_duty, d.total, d.due_date, d.created_at,
                c.customer_code, COALESCE(c.company_name, c.full_name, c.customer_code) AS customer_name
         FROM billing_documents d JOIN customers c ON c.id = d.customer_id
         WHERE d.created_at >= $1 AND d.created_at < $2 ORDER BY d.created_at",
    )
    .bind(start)
    .bind(end)
    .fetch_all(&state.db)
    .await?)
}

pub async fn reports(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<RangeQuery>) -> AppResult<Response> {
    if !(user.caps.finance || user.caps.investor) {
        return Ok(crate::flash::redirect("/backend/reports/costs"));
    }
    let (from, to) = range(&state, &q);
    let docs = report_docs(&state, from, to).await?;
    let totals = calc::report_totals(docs.iter().map(|d| (d.doc_type.as_str(), d.status.as_str(), d.total, d.vat)));
    page(
        &state,
        &headers,
        Some(&user),
        "staff/reports.html",
        context! { title => "Reports", subtitle => "Revenue & receivables", report_tab => "revenue", docs, totals, from => from.to_string(), to => to.to_string() },
    )
    .await
}

pub async fn reports_xlsx(State(state): State<AppState>, Staff(user): Staff, Query(q): Query<RangeQuery>) -> AppResult<Response> {
    use rust_xlsxwriter::{Format, Workbook};
    let (from, to) = range(&state, &q);
    let docs = report_docs(&state, from, to).await?;
    #[derive(sqlx::FromRow)]
    struct Cust {
        customer_code: String,
        customer_type: String,
        status: String,
        name: String,
        created_at: DateTime<Utc>,
    }
    let customers: Vec<Cust> = sqlx::query_as(
        "SELECT customer_code, customer_type::text AS customer_type, status::text AS status, COALESCE(company_name, full_name, '') AS name, created_at FROM customers ORDER BY customer_code",
    )
    .fetch_all(&state.db)
    .await?;
    let bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
        let mut wb = Workbook::new();
        let bold = Format::new().set_bold();
        let money = Format::new().set_num_format("#,##0");
        let ws = wb.add_worksheet().set_name("Billing documents")?;
        let head = ["Number", "Type", "Status", "Customer", "Subtotal (IDR)", "DPP (IDR)", "VAT (IDR)", "e-Meterai (IDR)", "Total (IDR)", "Due", "Created"];
        for (c, h) in head.iter().enumerate() {
            ws.write_with_format(0, c as u16, *h, &bold)?;
        }
        for (r, d) in docs.iter().enumerate() {
            let r = r as u32 + 1;
            ws.write(r, 0, d.doc_number.clone().unwrap_or_default())?;
            ws.write(r, 1, &d.doc_type)?;
            ws.write(r, 2, &d.status)?;
            ws.write(r, 3, format!("{} {}", d.customer_code, d.customer_name))?;
            for (c, v) in [d.subtotal, d.dpp, d.vat, d.stamp_duty, d.total].iter().enumerate() {
                ws.write_with_format(r, 4 + c as u16, *v as f64, &money)?;
            }
            ws.write(r, 9, d.due_date.map(|x| x.to_string()).unwrap_or_default())?;
            ws.write(r, 10, d.created_at.date_naive().to_string())?;
        }
        ws.autofit();
        let ws = wb.add_worksheet().set_name("Customers")?;
        for (c, h) in ["Code", "Type", "Status", "Name", "Joined"].iter().enumerate() {
            ws.write_with_format(0, c as u16, *h, &bold)?;
        }
        for (r, cu) in customers.iter().enumerate() {
            let r = r as u32 + 1;
            ws.write(r, 0, &cu.customer_code)?;
            ws.write(r, 1, &cu.customer_type)?;
            ws.write(r, 2, &cu.status)?;
            ws.write(r, 3, &cu.name)?;
            ws.write(r, 4, cu.created_at.date_naive().to_string())?;
        }
        ws.autofit();
        wb.save_to_buffer()
    })
    .await
    .map_err(|e| anyhow::anyhow!(e))?
    .map_err(|e| anyhow::anyhow!(e))?;
    audit(&state.db, Some(user.id), Some(&user.email), "export.report", "billing_document", None, Some(serde_json::json!({ "from": from, "to": to }))).await?;
    let name = format!("wisecloud-report-{from}_{to}.xlsx");
    Ok((
        [
            (header::CONTENT_TYPE, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
        ],
        bytes,
    )
        .into_response())
}

// ───────────── Tickets ─────────────

#[derive(Deserialize)]
pub struct TicketQuery {
    status: Option<String>,
}

pub async fn tickets(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<TicketQuery>) -> AppResult<Response> {
    let rows: Vec<Ticket> = sqlx::query_as(&format!("{TICKET_SELECT} ORDER BY t.created_at DESC LIMIT 1000")).fetch_all(&state.db).await?;
    let filter = q.status.unwrap_or_else(|| "OPEN".into());
    let filters: Vec<(&str, usize)> = ["ALL", "OPEN", "IN_PROGRESS", "APPROVED", "REJECTED", "CLOSED"]
        .iter()
        .map(|f| (*f, if *f == "ALL" { rows.len() } else { rows.iter().filter(|t| t.status == *f).count() }))
        .collect();
    let shown: Vec<&Ticket> = rows.iter().filter(|t| filter == "ALL" || t.status == filter).collect();
    let labels: Vec<&str> = shown.iter().map(|t| ticket_category_label(&t.category)).collect();
    page(
        &state,
        &headers,
        Some(&user),
        "staff/tickets.html",
        context! { title => "Tickets", subtitle => "Support & data center operations", shown, labels, filters, filter },
    )
    .await
}

pub async fn ticket_view(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let t: Ticket = sqlx::query_as(&format!("{TICKET_SELECT} WHERE t.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let messages = ticket_messages(&state.db, id).await?;
    let details = detail_rows(&t.details);
    let category = ticket_category_label(&t.category);
    page(
        &state,
        &headers,
        Some(&user),
        "ticket_view.html",
        context! { title => format!("{} · {}", t.ticket_no.clone().unwrap_or_default(), t.subject), ticket => t, messages, details, category, staff => true, back => "/backend/tickets" },
    )
    .await
}

#[derive(Deserialize)]
pub struct TicketStatusForm {
    status: String,
}

pub async fn ticket_status(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<TicketStatusForm>) -> AppResult<Response> {
    let back = format!("/backend/tickets/{id}");
    if !matches!(f.status.as_str(), "IN_PROGRESS" | "APPROVED" | "REJECTED" | "CLOSED") {
        return Err(AppError::BadRequest("Unknown status".into()));
    }
    let (status, category, epass): (String, String, Option<String>) =
        sqlx::query_as("SELECT status::text, category::text, epass_code FROM tickets WHERE id = $1").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    if status == "CLOSED" {
        return Err(AppError::flash(back, "Closed tickets cannot change status."));
    }
    if status == f.status {
        return Err(AppError::flash(back, "The ticket already has that status."));
    }
    // E-Pass is generated server-side with a CSPRNG (the original generated it in the browser).
    let new_epass = if f.status == "APPROVED" && category == "VISIT_DC" { Some(epass.unwrap_or_else(security::epass_code)) } else { None };
    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE tickets SET status = $2::ticket_status, epass_code = $3 WHERE id = $1").bind(id).bind(&f.status).bind(&new_epass).execute(&mut *tx).await?;
    audit(&mut *tx, Some(user.id), Some(&user.email), &format!("ticket.{}", f.status.to_lowercase()), "ticket", Some(id), new_epass.as_ref().map(|_| serde_json::json!({ "epass_issued": true }))).await?;
    tx.commit().await?;
    Ok(redirect_ok(&back, "Ticket updated."))
}

pub async fn ticket_reply(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, mp: axum::extract::Multipart) -> AppResult<Response> {
    let back = format!("/backend/tickets/{id}");
    let f = crate::util::read_multipart(mp, &back).await?;
    post_reply(&state, id, &user, &f.text("body"), f.file("file"), &back).await?;
    Ok(redirect_ok(&back, "Reply sent."))
}

#[derive(Deserialize)]
pub struct PriorityForm {
    priority: String,
}

/// Staff change a ticket's priority (Low / Normal / High / Urgent).
pub async fn ticket_priority(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<PriorityForm>) -> AppResult<Response> {
    let back = format!("/backend/tickets/{id}");
    if !user.caps.noc {
        return Err(AppError::Forbidden);
    }
    if !matches!(f.priority.as_str(), "LOW" | "NORMAL" | "HIGH" | "URGENT") {
        return Err(AppError::flash(&back, "Choose a priority."));
    }
    let n = sqlx::query("UPDATE tickets SET priority = $2, updated_at = now() WHERE id = $1").bind(id).bind(&f.priority).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(AppError::NotFound);
    }
    audit(&state.db, Some(user.id), Some(&user.email), "ticket.priority", "ticket", Some(id), Some(serde_json::json!({ "priority": f.priority }))).await?;
    Ok(redirect_ok(&back, "Priority updated."))
}

// ───────────── Network monitors ─────────────

pub async fn monitors(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff) -> AppResult<Response> {
    let rows: Vec<MonitorRow> = sqlx::query_as(&format!("{MONITOR_SELECT} ORDER BY m.name")).fetch_all(&state.db).await?;
    let monitors = build_monitor_views(&state.db, rows).await?;
    let webhook_url = format!("{}/api/public/uptime/webhook", state.cfg.app_url);
    let token = if user.is_superuser { crate::settings::kuma_token(&state).await } else { None };
    page(
        &state,
        &headers,
        Some(&user),
        "staff/monitors.html",
        context! { title => "Network Monitor", subtitle => "Uptime Kuma engine · customers only see monitors you assign", monitors, webhook_url, token => token.clone(), kuma_key => token, refresh => 30 },
    )
    .await
}

#[derive(Deserialize)]
pub struct KumaTokenForm {
    token: Option<String>,
}

/// Simpan token webhook dari halaman Monitor. Kosong = buat otomatis. Hanya superuser.
pub async fn save_kuma_token(State(state): State<AppState>, Staff(user): Staff, Form(f): Form<KumaTokenForm>) -> AppResult<Response> {
    let back = "/backend/monitors";
    if !user.is_superuser {
        return Err(AppError::Forbidden);
    }
    let token = match f.token.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) if (16..=200).contains(&s.len()) && s.chars().all(|c| c.is_ascii_graphic()) => s.to_string(),
        Some(_) => return Err(AppError::flash(back, "The token needs 16 to 200 characters without spaces.")),
        None => format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple()),
    };
    let value = serde_json::json!({ "token_enc": crate::settings::seal_secret(&state.cfg.app_secret, &token) });
    sqlx::query("INSERT INTO app_settings (key, value, updated_by) VALUES ('uptime_kuma', $1, $2) ON CONFLICT (key) DO UPDATE SET value = $1, updated_by = $2, updated_at = now()")
        .bind(value)
        .bind(user.id)
        .execute(&state.db)
        .await?;
    audit(&state.db, Some(user.id), Some(&user.email), "monitor.token_changed", "setting", None, None).await?;
    Ok(redirect_ok(back, "Saved."))
}

#[derive(Deserialize)]
pub struct MonitorForm {
    id: Option<String>,
    name: String,
    location: Option<String>,
    category: String,
    kuma_id: Option<String>,
    is_active: Option<String>,
}

pub async fn save_monitor(State(state): State<AppState>, Staff(user): Staff, Form(f): Form<MonitorForm>) -> AppResult<Response> {
    let back = "/backend/monitors";
    if !len_between(&f.name, 1, 120) || !matches!(f.category.as_str(), "FACILITY" | "DEDICATED" | "TRANSIT") {
        return Err(AppError::flash(back, "Enter a name and category."));
    }
    let kuma = match f.kuma_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => Some(s.parse::<i32>().ok().filter(|v| *v > 0).ok_or_else(|| AppError::flash(back, "Uptime Kuma monitor ID must be a positive number."))?),
        None => None,
    };
    let location: Option<String> = f.location.map(|l| l.trim().chars().take(120).collect()).filter(|l: &String| !l.is_empty());
    let active = f.is_active.is_some();
    let id = f.id.as_deref().filter(|s| !s.is_empty()).map(Uuid::parse_str).transpose().map_err(|_| AppError::BadRequest("bad id".into()))?;
    let res = match id {
        Some(id) => sqlx::query("UPDATE network_monitors SET name = $2, location = $3, category = $4, kuma_monitor_id = $5, is_active = $6 WHERE id = $1")
            .bind(id)
            .bind(f.name.trim())
            .bind(&location)
            .bind(&f.category)
            .bind(kuma)
            .bind(active)
            .execute(&state.db)
            .await,
        None => sqlx::query("INSERT INTO network_monitors (name, location, category, kuma_monitor_id, is_active) VALUES ($1, $2, $3, $4, $5)")
            .bind(f.name.trim())
            .bind(&location)
            .bind(&f.category)
            .bind(kuma)
            .bind(active)
            .execute(&state.db)
            .await,
    };
    if let Err(e) = res {
        let e: AppError = e.into();
        return Err(if e.is_unique_violation() { AppError::flash(back, "That Uptime Kuma monitor ID is already linked.") } else { e });
    }
    audit(&state.db, Some(user.id), Some(&user.email), "monitor.saved", "network_monitor", id, Some(serde_json::json!({ "name": f.name.trim(), "kuma": kuma }))).await?;
    Ok(redirect_ok(back, "Monitor saved."))
}

#[derive(Deserialize)]
pub struct ConfirmForm {
    #[serde(default)]
    confirm: String,
}

pub async fn delete_monitor(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<ConfirmForm>) -> AppResult<Response> {
    let name: String = sqlx::query_scalar("SELECT name FROM network_monitors WHERE id = $1").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    if f.confirm.trim() != name.trim() {
        return Err(AppError::flash(format!("/backend/monitors/{id}"), "Type the monitor name to confirm deletion."));
    }
    sqlx::query("DELETE FROM network_monitors WHERE id = $1").bind(id).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "monitor.deleted", "network_monitor", Some(id), None).await?;
    Ok(redirect_ok("/backend/monitors", "Monitor deleted."))
}

pub async fn monitor_edit(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let rows: Vec<MonitorRow> = sqlx::query_as(&format!("{MONITOR_SELECT} WHERE m.id = $1")).bind(id).fetch_all(&state.db).await?;
    let m = build_monitor_views(&state.db, rows).await?.into_iter().next().ok_or(AppError::NotFound)?;
    let customers = customer_options(&state.db, false).await?;
    let assigned: Vec<Uuid> = sqlx::query_scalar("SELECT customer_id FROM monitor_assignments WHERE monitor_id = $1").bind(id).fetch_all(&state.db).await?;
    page(
        &state,
        &headers,
        Some(&user),
        "staff/monitor_edit.html",
        context! { title => format!("Monitor · {}", m.name), subtitle => "Settings & customer access", m, customers, assigned },
    )
    .await
}

#[derive(Deserialize)]
pub struct AccessForm {
    #[serde(default)]
    customer_ids: Vec<Uuid>,
}

/// Replaces the full set of customers allowed to see one monitor, atomically.
pub async fn monitor_access(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, axum_extra::extract::Form(f): axum_extra::extract::Form<AccessForm>) -> AppResult<Response> {
    let mut ids = f.customer_ids;
    ids.sort();
    ids.dedup();
    let mut tx = state.db.begin().await?;
    let found: Option<Uuid> = sqlx::query_scalar("SELECT id FROM network_monitors WHERE id = $1 FOR UPDATE").bind(id).fetch_optional(&mut *tx).await?;
    if found.is_none() {
        return Err(AppError::NotFound);
    }
    sqlx::query("DELETE FROM monitor_assignments WHERE monitor_id = $1 AND NOT (customer_id = ANY($2))").bind(id).bind(&ids).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO monitor_assignments (monitor_id, customer_id) SELECT $1, c FROM unnest($2::uuid[]) c ON CONFLICT (monitor_id, customer_id) DO NOTHING")
        .bind(id)
        .bind(&ids)
        .execute(&mut *tx)
        .await?;
    audit(&mut *tx, Some(user.id), Some(&user.email), "monitor.access", "network_monitor", Some(id), Some(serde_json::json!({ "customers": ids.len() }))).await?;
    tx.commit().await?;
    Ok(redirect_ok(&format!("/backend/monitors/{id}"), "Customer access updated."))
}

// ───────────── Billing lifecycle (H-7/H-3 reminders, H+1 overdue, H+7 suspend, H+30 terminate) ─────────────

/// Applies every due stage once; idempotent through `lifecycle_stage`. Returns the number of changes.
pub async fn run_lifecycle(state: &AppState) -> AppResult<u32> {
    let today = local_today(state);
    #[derive(sqlx::FromRow)]
    struct Due {
        id: Uuid,
        doc_number: Option<String>,
        due_date: NaiveDate,
        lifecycle_stage: Option<String>,
    }
    let docs: Vec<Due> = sqlx::query_as(
        "SELECT id, doc_number, due_date, lifecycle_stage FROM billing_documents
         WHERE doc_type = 'INV' AND status IN ('APPROVED','SENT') AND due_date IS NOT NULL AND due_date <= $1",
    )
    .bind(today + Duration::days(7))
    .fetch_all(&state.db)
    .await?;
    let mut applied = 0;
    for d in docs {
        let Some(stage) = calc::next_stage(d.due_date, today, d.lifecycle_stage.as_deref()) else { continue };
        let mut tx = state.db.begin().await?;
        // Re-check under a row lock so concurrent runs cannot apply a stage twice.
        let row: Option<(String, Option<String>, Uuid, Uuid)> = sqlx::query_as(
            "SELECT d.status::text, d.lifecycle_stage, d.customer_id, c.user_id FROM billing_documents d JOIN customers c ON c.id = d.customer_id WHERE d.id = $1 FOR UPDATE OF d",
        )
        .bind(d.id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((status, last, customer_id, user_id)) = row else { continue };
        if !matches!(status.as_str(), "APPROVED" | "SENT") || calc::next_stage(d.due_date, today, last.as_deref()) != Some(stage) {
            continue;
        }
        // Reminders only: services are suspended by NOC by hand (suspend task after three unpaid months, see
        // collections.rs); nothing is switched off or terminated automatically.
        let _ = customer_id;
        let (title, body) = calc::stage_copy(stage, d.doc_number.as_deref().unwrap_or("Invoice"));
        sqlx::query("INSERT INTO notifications (user_id, title, body, link) VALUES ($1, $2, $3, $4)").bind(user_id).bind(title).bind(body).bind(format!("/user/billing/{}", d.id)).execute(&mut *tx).await?;
        sqlx::query("UPDATE billing_documents SET lifecycle_stage = $2 WHERE id = $1").bind(d.id).bind(stage).execute(&mut *tx).await?;
        audit(&mut *tx, None, None, &format!("lifecycle.{stage}"), "billing_document", Some(d.id), None).await?;
        tx.commit().await?;
        applied += 1;
    }
    Ok(applied)
}

/// Internet Partnership: biaya bulanan (MRC) tanpa PPN, instalasi tetap kena PPN. Berlaku untuk penawaran dan faktur.
async fn kso_totals(state: &AppState, line: Option<&str>, lines: &[(Line, &str)], is_ent: bool) -> AppResult<calc::Totals> {
    let plain: Vec<Line> = lines.iter().map(|(l, _)| l.clone()).collect();
    let descs: Vec<&str> = plain.iter().map(|l| l.description.as_str()).collect();
    let exempt = if super::billing_pdf::is_kso_quote(&state.db, line, &descs).await? {
        lines.iter().filter(|(_, k)| *k == "MRC").map(|(l, _)| l.amount()).sum()
    } else {
        0
    };
    Ok(calc::compute_totals_exempt(&plain, exempt, is_ent))
}

/// One quotation = one S&K template: catalogue products from categories with different templates go on separate quotations
/// (so a KSO quotation never mixes with other products).
async fn one_terms_template(state: &AppState, doc_type: &str, plain: &[Line], back: &str) -> AppResult<()> {
    if doc_type != "QUO" {
        return Ok(());
    }
    let names: Vec<String> = plain.iter().map(|l| l.description.trim().to_lowercase()).collect();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT pc.service_line::text || ':' || COALESCE(pc.sk_template_id::text, pc.sk_template))
         FROM products p JOIN product_categories pc ON pc.id = p.category_id WHERE lower(p.name) = ANY($1)",
    )
    .bind(&names)
    .fetch_one(&state.db)
    .await?;
    if n > 1 {
        return Err(AppError::flash(back, "Products from categories with different S&K templates (e.g. KSO and others) must go on separate quotations."));
    }
    Ok(())
}

