//! Stage 4b — service documents generated from customer data: the subscription form (FAB) and the Berita Acara (BA)
//! for Wise Network. Work orders (SPK) live in `spk.rs`.
//!
//! FAB flow: created automatically once a Wise Network quotation is accepted and the customer is verified (DRAFT) →
//! the customer (or staff) fills in the installation site → submitted (PENDING_APPROVAL) → CTO/Direktur approves
//! (APPROVED, PDF issued) → the customer signs: enterprise uploads the signed & stamped scan, personal clicks "Agree"
//! (SIGNED). Staff may upload the signed copy on the customer's behalf; everything is audited.
//!
//! BA flow: created when the FAB is signed (DRAFT) → staff fill in the installation schedule, the OTC payment date and
//! the instalments → CTO/Direktur approves → the customer signs the same way as the FAB → the OTC invoices are drafted
//! (one per instalment, awaiting approval in Billing) and NOC can issue the work order (SPK).

use super::billing_pdf::{pdf_response, render_form, FormDoc, Letterhead, Signer};
use super::shared::*;
use crate::auth::{Client, CurrentUser, Staff};
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::i18n;
use crate::render::{page, BRAND_LEGAL};
use crate::state::AppState;
use crate::storage::clean_name;
use crate::util::{audit, len_between, read_multipart, valid_phone, FormData};
use axum::extract::{Multipart, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Form;
use crate::calc::{self, Line};
use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use rust_decimal::Decimal;
use minijinja::context;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize, sqlx::FromRow, Clone)]
pub struct ServiceDoc {
    pub id: Uuid,
    pub doc_kind: String,
    pub doc_number: Option<String>,
    pub customer_id: Uuid,
    pub quotation_id: Option<Uuid>,
    pub service_line: Option<String>,
    pub status: String,
    pub data: sqlx::types::Json<serde_json::Value>,
    pub revision_note: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    pub signed_at: Option<DateTime<Utc>>,
    pub signed_via: Option<String>,
    pub signed_name: Option<String>,
    pub signed_original_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub customer_code: String,
    pub customer_type: String,
    pub customer_name: String,
    pub customer_user_id: Uuid,
    pub quotation_number: Option<String>,
    pub parent_id: Option<Uuid>,
    pub parent_number: Option<String>,
}

const DOC_SQL: &str = "SELECT s.id, s.doc_kind, s.doc_number, s.customer_id, s.quotation_id, s.service_line::text AS service_line, s.status, s.data,
        s.revision_note, s.approved_at, s.signed_at, s.signed_via, s.signed_name, s.signed_original_name, s.created_at,
        c.customer_code, c.customer_type::text AS customer_type, COALESCE(c.company_name, c.full_name, c.customer_code) AS customer_name,
        c.user_id AS customer_user_id, q.doc_number AS quotation_number, s.parent_id, p.doc_number AS parent_number
     FROM service_docs s JOIN customers c ON c.id = s.customer_id LEFT JOIN billing_documents q ON q.id = s.quotation_id
     LEFT JOIN service_docs p ON p.id = s.parent_id";

impl ServiceDoc {
    fn field(&self, k: &str) -> String {
        self.data.0.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string()
    }
}

pub fn kind_label(kind: &str) -> &'static str {
    match kind {
        "FAB" => "Subscription form (FAB)",
        "BA" => "Activation agreement (BA)",
        "SPK" => "Work order (SPK)",
        "BAA" => "Activation report (BAA)",
        "BAST" => "Handover report (BAST)",
        "PKS" => "Cooperation agreement (PKS)",
        _ => "Service change agreement",
    }
}

/// The customer sees a BA only once it has been approved for signature.
fn customer_visible(doc: &ServiceDoc) -> bool {
    doc.status != "CANCELLED" && !(doc.doc_kind == "BA" && matches!(doc.status.as_str(), "DRAFT" | "PENDING_APPROVAL"))
}

async fn load(state: &AppState, id: Uuid) -> AppResult<ServiceDoc> {
    sqlx::query_as(&format!("{DOC_SQL} WHERE s.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)
}

async fn notify_user(state: &AppState, user_id: Uuid, title: &str, body: &str, link: &str) -> AppResult<()> {
    sqlx::query("INSERT INTO notifications (user_id, title, body, link) VALUES ($1, $2, $3, $4)").bind(user_id).bind(title).bind(body).bind(link).execute(&state.db).await?;
    Ok(())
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

// ───────────── Automatic creation ─────────────

/// Creates the FAB draft for an accepted Wise Network quotation of a verified customer (once per quotation).
pub async fn ensure_fab(state: &AppState, quotation_id: Uuid, actor: Option<(Uuid, &str)>) -> AppResult<Option<Uuid>> {
    let row: Option<(Uuid, Option<String>, Uuid, String)> = sqlx::query_as(
        "SELECT c.id, c.address, c.user_id, COALESCE(q.doc_number, '') FROM billing_documents q JOIN customers c ON c.id = q.customer_id
         WHERE q.id = $1 AND q.doc_type = 'QUO' AND q.service_line = 'NETWORK' AND q.accepted_at IS NOT NULL AND q.status <> 'CANCELLED'
           AND c.status = 'VERIFIED' AND c.archived_at IS NULL
           AND NOT EXISTS (SELECT 1 FROM service_docs s WHERE s.quotation_id = q.id AND s.doc_kind = 'FAB' AND s.status <> 'CANCELLED')",
    )
    .bind(quotation_id)
    .fetch_optional(&state.db)
    .await?;
    let Some((customer_id, address, user_id, quote_no)) = row else { return Ok(None) };
    let data = serde_json::json!({ "install_address": address.unwrap_or_default(), "site_pic": "", "site_phone": "" });
    let inserted: Option<(Uuid, String)> = sqlx::query_as(
        "INSERT INTO service_docs (doc_kind, customer_id, quotation_id, service_line, data, created_by)
         VALUES ('FAB', $1, $2, 'NETWORK', $3, $4) ON CONFLICT DO NOTHING RETURNING id, doc_number",
    )
    .bind(customer_id)
    .bind(quotation_id)
    .bind(sqlx::types::Json(data))
    .bind(actor.map(|a| a.0))
    .fetch_optional(&state.db)
    .await?;
    let Some((id, number)) = inserted else { return Ok(None) };
    audit(&state.db, actor.map(|a| a.0), actor.map(|a| a.1), "doc.created", "service_doc", Some(id), Some(serde_json::json!({ "kind": "FAB", "number": number, "quotation": quote_no }))).await?;
    notify_user(state, user_id, "Complete your subscription form", &format!("{number} · {quote_no}"), &format!("/user/docs/{id}")).await?;
    Ok(Some(id))
}

/// After a customer is verified: FABs for every accepted Wise Network quotation still without one.
pub async fn ensure_fabs_for_customer(state: &AppState, customer_id: Uuid, actor: Option<(Uuid, &str)>) -> AppResult<()> {
    let quotes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM billing_documents WHERE customer_id = $1 AND doc_type = 'QUO' AND service_line = 'NETWORK' AND accepted_at IS NOT NULL AND status <> 'CANCELLED'",
    )
    .bind(customer_id)
    .fetch_all(&state.db)
    .await?;
    for q in quotes {
        ensure_fab(state, q, actor).await?;
    }
    Ok(())
}

// ───────────── Shared actions (staff & customer) ─────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct DocForm {
    install_address: String,
    site_pic: String,
    site_phone: String,
    install_date: String,
    install_time: String,
    otc_due_date: String,
    otc_terms: String,
    otc_custom: String,
    otc_interval: String,
    notes: String,
    submit: Option<String>,
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// OTC instalments in percent: lunas (100), 2× 50/50, or a custom list such as "30,70" (2–6 parts, summing to 100).
pub fn otc_percents(terms: &str, custom: &str) -> Result<Vec<i64>, &'static str> {
    match terms {
        "FULL" | "" => Ok(vec![100]),
        "HALF" => Ok(vec![50, 50]),
        "CUSTOM" => {
            let parts: Result<Vec<i64>, _> = custom.split([',', '/', ';']).map(|p| p.trim().trim_end_matches('%').trim().parse::<i64>()).collect();
            let parts = parts.map_err(|_| "Write the instalments as percentages, e.g. 30,70.")?;
            if parts.len() < 2 || parts.len() > 6 || parts.iter().any(|p| *p < 1 || *p > 99) || parts.iter().sum::<i64>() != 100 {
                return Err("Instalments must be 2 to 6 percentages that add up to 100.");
            }
            Ok(parts)
        }
        _ => Err("Choose how the installation fee is paid."),
    }
}

async fn save_doc(state: &AppState, doc: &ServiceDoc, f: &DocForm, actor: &CurrentUser, back: &str) -> AppResult<bool> {
    match doc.doc_kind.as_str() {
        "FAB" => save_fab(state, doc, f, actor, back).await,
        "BA" if actor.is_staff => save_ba(state, doc, f, actor, back).await,
        _ => Err(AppError::flash(back, "This form can no longer be changed.")),
    }
}

/// Staff fill in the BA: schedule, OTC payment date and instalments. With `submit` it goes to the CTO/Direktur.
async fn save_ba(state: &AppState, doc: &ServiceDoc, f: &DocForm, actor: &CurrentUser, back: &str) -> AppResult<bool> {
    if doc.status != "DRAFT" {
        return Err(AppError::flash(back, "This form can no longer be changed."));
    }
    if !(actor.caps.sales || actor.caps.noc || actor.caps.approve) {
        return Err(AppError::flash(back, "Only sales, NOC or approvers can fill in the Berita Acara."));
    }
    let submit = f.submit.is_some();
    let date = f.install_date.trim();
    let time = f.install_time.trim();
    let due = f.otc_due_date.trim();
    let terms = f.otc_terms.trim();
    let custom = squash(&f.otc_custom);
    let interval = f.otc_interval.trim();
    let notes: String = f.notes.trim().chars().take(1000).collect();
    let date_ok = |d: &str| NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok();
    if (!date.is_empty() && !date_ok(date)) || (!due.is_empty() && !date_ok(due)) || (!time.is_empty() && NaiveTime::parse_from_str(time, "%H:%M").is_err()) {
        return Err(AppError::flash(back, "Check the dates and the time."));
    }
    let interval_n: i64 = if interval.is_empty() { 30 } else { interval.parse().unwrap_or(0) };
    if !(1..=180).contains(&interval_n) {
        return Err(AppError::flash(back, "Days between instalments must be 1–180."));
    }
    if submit {
        if date.is_empty() || due.is_empty() {
            return Err(AppError::flash(back, "Fill in the installation date and the OTC payment date."));
        }
        otc_percents(terms, &custom).map_err(|m| AppError::flash(back, m))?;
    }
    let mut data = doc.data.0.clone();
    if let Some(o) = data.as_object_mut() {
        for (k, v) in [("install_date", date.to_string()), ("install_time", time.to_string()), ("otc_due_date", due.to_string()), ("otc_terms", if terms.is_empty() { "FULL".to_string() } else { terms.to_string() }), ("otc_custom", custom), ("otc_interval", interval_n.to_string()), ("notes", notes)] {
            o.insert(k.to_string(), serde_json::Value::String(v));
        }
    }
    sqlx::query("UPDATE service_docs SET data = $2, status = $3, revision_note = CASE WHEN $4 THEN NULL ELSE revision_note END WHERE id = $1 AND status = 'DRAFT'")
        .bind(doc.id)
        .bind(sqlx::types::Json(data))
        .bind(if submit { "PENDING_APPROVAL" } else { "DRAFT" })
        .bind(submit)
        .execute(&state.db)
        .await?;
    audit(&state.db, Some(actor.id), Some(&actor.email), if submit { "doc.submitted" } else { "doc.saved" }, "service_doc", Some(doc.id), None).await?;
    if submit {
        let number = doc.doc_number.clone().unwrap_or_default();
        notify_roles(state, &["direktur", "cto"], "Berita Acara awaiting approval", &format!("{number} · {}", doc.customer_name), &format!("/backend/docs/{}", doc.id)).await?;
    }
    Ok(submit)
}

/// Creates the BA draft once the FAB is signed (one per FAB).
pub async fn ensure_ba(state: &AppState, fab: &ServiceDoc, actor: Option<(Uuid, &str)>) -> AppResult<Option<Uuid>> {
    if fab.doc_kind != "FAB" || fab.status != "SIGNED" {
        return Ok(None);
    }
    let data = serde_json::json!({
        "install_address": fab.field("install_address"), "site_pic": fab.field("site_pic"), "site_phone": fab.field("site_phone"),
        "install_date": "", "install_time": "", "otc_due_date": "", "otc_terms": "FULL", "otc_custom": "", "otc_interval": "30", "notes": ""
    });
    let inserted: Option<(Uuid, String)> = sqlx::query_as(
        "INSERT INTO service_docs (doc_kind, customer_id, quotation_id, service_line, data, created_by, parent_id)
         VALUES ('BA', $1, $2, $3::service_line, $4, $5, $6) ON CONFLICT DO NOTHING RETURNING id, doc_number",
    )
    .bind(fab.customer_id)
    .bind(fab.quotation_id)
    .bind(fab.service_line.as_deref())
    .bind(sqlx::types::Json(data))
    .bind(actor.map(|a| a.0))
    .bind(fab.id)
    .fetch_optional(&state.db)
    .await?;
    let Some((id, number)) = inserted else { return Ok(None) };
    audit(&state.db, actor.map(|a| a.0), actor.map(|a| a.1), "doc.created", "service_doc", Some(id), Some(serde_json::json!({ "kind": "BA", "number": number, "fab": fab.doc_number }))).await?;
    notify_roles(state, &["direktur", "cto", "manager"], "Berita Acara to complete", &format!("{number} · {}", fab.customer_name), &format!("/backend/docs/{id}")).await?;
    Ok(Some(id))
}

/// Drafts the OTC invoices of a signed BA: every non-monthly line of the quotation, split into the agreed instalments.
/// They wait for approval in Billing like any other invoice. Runs once per BA.
async fn create_otc_invoices(state: &AppState, ba: &ServiceDoc, actor: &CurrentUser) -> AppResult<usize> {
    let Some(quote) = ba.quotation_id else { return Ok(0) };
    let items: Vec<BillingItem> = doc_items(&state.db, quote).await?.into_iter().filter(|i| i.line_kind != "MRC" && i.amount > 0).collect();
    if items.is_empty() {
        return Ok(0);
    }
    let pcts = otc_percents(&ba.field("otc_terms"), &ba.field("otc_custom")).unwrap_or_else(|_| vec![100]);
    let today = Utc::now().date_naive();
    let first_due = NaiveDate::parse_from_str(&ba.field("otc_due_date"), "%Y-%m-%d").unwrap_or(today);
    let interval: i64 = ba.field("otc_interval").parse().ok().filter(|n| (1..=180).contains(n)).unwrap_or(30);
    let ent = ba.customer_type == "ENT";
    let number = ba.doc_number.clone().unwrap_or_default();
    let mut tx = state.db.begin().await?;
    // Serialise per BA so a double submit cannot draft the invoices twice.
    sqlx::query("SELECT id FROM service_docs WHERE id = $1 FOR UPDATE").bind(ba.id).execute(&mut *tx).await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM billing_documents WHERE source_doc_id = $1)").bind(ba.id).fetch_one(&mut *tx).await?;
    if exists {
        return Ok(0);
    }
    let n = pcts.len();
    let mut used = vec![0_i64; items.len()];
    let mut created = Vec::new();
    for (ti, pct) in pcts.iter().enumerate() {
        let mut lines: Vec<(Line, &str)> = Vec::new();
        for (k, it) in items.iter().enumerate() {
            let portion = if ti + 1 == n { it.amount - used[k] } else { (it.amount * pct + 50) / 100 };
            used[k] += portion;
            if portion <= 0 {
                continue;
            }
            let description = if n > 1 { format!("{} — Termin {}/{} ({}%)", it.description, ti + 1, n, pct) } else { it.description.clone() };
            lines.push((Line { description, quantity: Decimal::ONE, unit_price: portion }, it.line_kind.as_str()));
        }
        if lines.is_empty() {
            continue;
        }
        let plain: Vec<Line> = lines.iter().map(|(l, _)| l.clone()).collect();
        let t = calc::compute_totals(&plain, ent);
        let due = first_due + Duration::days(interval * ti as i64);
        let issue = today.min(due);
        let note = if n > 1 { format!("OTC {number} — termin {}/{} ({pct}%).", ti + 1, n) } else { format!("OTC {number}.") };
        let (doc_id, doc_number): (Uuid, String) = sqlx::query_as(
            "INSERT INTO billing_documents (doc_type, customer_id, issue_date, due_date, notes, created_by, subtotal, dpp, vat, stamp_duty, total, service_line, source_doc_id)
             VALUES ('INV', $1, $2, $3, $4, $5, $6, $7, $8, 0, $9, $10::service_line, $11) RETURNING id, doc_number",
        )
        .bind(ba.customer_id)
        .bind(issue)
        .bind(due)
        .bind(&note)
        .bind(actor.id)
        .bind(t.subtotal)
        .bind(t.dpp)
        .bind(t.vat)
        .bind(t.total)
        .bind(ba.service_line.as_deref())
        .bind(ba.id)
        .fetch_one(&mut *tx)
        .await?;
        for (i, (l, kind)) in lines.iter().enumerate() {
            sqlx::query("INSERT INTO billing_items (document_id, description, quantity, unit_price, amount, sort_order, line_kind) VALUES ($1,$2,$3,$4,$5,$6,$7::line_kind)")
                .bind(doc_id)
                .bind(&l.description)
                .bind(l.quantity)
                .bind(l.unit_price)
                .bind(l.amount())
                .bind(i as i32)
                .bind(kind)
                .execute(&mut *tx)
                .await?;
        }
        audit(&mut *tx, Some(actor.id), Some(&actor.email), "billing.otc_from_ba", "billing_document", Some(doc_id), Some(serde_json::json!({ "doc_number": doc_number, "ba": number, "termin": ti + 1, "of": n, "total": t.total })))
            .await?;
        created.push(doc_number);
    }
    sqlx::query(
        "INSERT INTO notifications (user_id, title, body, link)
         SELECT DISTINCT user_id, 'OTC invoice awaiting approval', $1, '/backend/billing?tab=pending' FROM user_roles
         WHERE role IN ('direktur', 'cto', 'admin') AND account_enabled(user_id)",
    )
    .bind(format!("{} · {number}", created.join(", ")))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(created.len())
}

/// Saves the installation site; with `submit` the FAB goes to the CTO/Direktur for approval.
async fn save_fab(state: &AppState, doc: &ServiceDoc, f: &DocForm, actor: &CurrentUser, back: &str) -> AppResult<bool> {
    if doc.doc_kind != "FAB" || doc.status != "DRAFT" {
        return Err(AppError::flash(back, "This form can no longer be changed."));
    }
    let address = f.install_address.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    let pic = f.site_pic.split_whitespace().collect::<Vec<_>>().join(" ");
    let phone = f.site_phone.trim().to_string();
    let submit = f.submit.is_some();
    if submit && (!len_between(&address, 10, 400) || !len_between(&pic, 2, 120) || !valid_phone(&phone)) {
        return Err(AppError::flash(back, "Fill in the installation address, the site contact and a valid phone number."));
    }
    if address.chars().count() > 400 || pic.chars().count() > 120 || phone.chars().count() > 32 {
        return Err(AppError::flash(back, "Some fields are too long."));
    }
    let data = serde_json::json!({ "install_address": address, "site_pic": pic, "site_phone": phone });
    sqlx::query("UPDATE service_docs SET data = $2, status = $3, revision_note = CASE WHEN $4 THEN NULL ELSE revision_note END WHERE id = $1 AND status = 'DRAFT'")
        .bind(doc.id)
        .bind(sqlx::types::Json(data))
        .bind(if submit { "PENDING_APPROVAL" } else { "DRAFT" })
        .bind(submit)
        .execute(&state.db)
        .await?;
    audit(&state.db, Some(actor.id), Some(&actor.email), if submit { "doc.submitted" } else { "doc.saved" }, "service_doc", Some(doc.id), None).await?;
    if submit {
        let number = doc.doc_number.clone().unwrap_or_default();
        notify_roles(state, &["direktur", "cto"], "Subscription form awaiting approval", &format!("{number} · {}", doc.customer_name), &format!("/backend/docs/{}", doc.id)).await?;
    }
    Ok(submit)
}

/// Records the customer's signature: enterprise needs the signed & stamped scan, personal agrees in the portal.
async fn sign(state: &AppState, doc: &ServiceDoc, f: &FormData, via: &str, actor: &CurrentUser, back: &str) -> AppResult<()> {
    if doc.status != "APPROVED" {
        return Err(AppError::flash(back, "Only an approved document can be signed."));
    }
    let name = f.text("name").split_whitespace().collect::<Vec<_>>().join(" ");
    if !len_between(&name, 2, 120) {
        return Err(AppError::flash(back, "Enter the name of the person signing."));
    }
    let file = f.file("file");
    if doc.customer_type == "ENT" && file.is_none() {
        return Err(AppError::flash(back, "Upload the signed and stamped document."));
    }
    if doc.customer_type == "IND" && via == "PORTAL" && f.opt("agree").is_none() {
        return Err(AppError::flash(back, "Tick the box to agree."));
    }
    let stored = match file {
        Some(file) => Some((state.storage.save(doc.id, file).await.map_err(|m| AppError::flash(back, m))?, clean_name(&file.file_name))),
        None => None,
    };
    let res = sqlx::query(
        "UPDATE service_docs SET status = 'SIGNED', signed_at = now(), signed_via = $2, signed_name = $3, signed_by = $4,
                signed_path = $5, signed_mime = $6, signed_original_name = $7, signed_size = $8
         WHERE id = $1 AND status = 'APPROVED'",
    )
    .bind(doc.id)
    .bind(via)
    .bind(&name)
    .bind(actor.id)
    .bind(stored.as_ref().map(|s| s.0.path.clone()))
    .bind(stored.as_ref().map(|s| s.0.kind.mime()))
    .bind(stored.as_ref().map(|s| s.1.clone()))
    .bind(stored.as_ref().map(|s| s.0.size))
    .execute(&state.db)
    .await?;
    if res.rows_affected() != 1 {
        if let Some((s, _)) = &stored {
            state.storage.remove(&s.path).await;
        }
        return Err(AppError::flash(back, "The document changed; refresh and try again."));
    }
    audit(&state.db, Some(actor.id), Some(&actor.email), "doc.signed", "service_doc", Some(doc.id), Some(serde_json::json!({ "via": via, "name": name, "file": stored.as_ref().map(|s| s.1.clone()) })))
        .await?;
    let number = doc.doc_number.clone().unwrap_or_default();
    let title = if doc.doc_kind == "BA" { "Berita Acara signed" } else { "Subscription form signed" };
    notify_roles(state, &["direktur", "cto", "manager", "admin"], title, &format!("{number} · {}", doc.customer_name), &format!("/backend/docs/{}", doc.id)).await?;
    let signed = load(state, doc.id).await?;
    match doc.doc_kind.as_str() {
        "FAB" => {
            ensure_ba(state, &signed, Some((actor.id, &actor.email))).await?;
        }
        "BA" => {
            create_otc_invoices(state, &signed, actor).await?;
        }
        _ => {}
    }
    Ok(())
}

// ───────────── Staff ─────────────

#[derive(Deserialize)]
pub struct DocsQuery {
    status: Option<String>,
    q: Option<String>,
}

pub async fn staff_list(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<DocsQuery>) -> AppResult<Response> {
    let status = match q.status.as_deref() {
        Some(s @ ("DRAFT" | "PENDING_APPROVAL" | "APPROVED" | "SIGNED" | "CANCELLED")) => s.to_string(),
        _ => "ALL".to_string(),
    };
    let search = q.q.unwrap_or_default().trim().to_lowercase();
    let rows: Vec<ServiceDoc> = sqlx::query_as(&format!("{DOC_SQL} ORDER BY s.created_at DESC LIMIT 500")).fetch_all(&state.db).await?;
    let count = |s: &str| rows.iter().filter(|r| r.status == s).count();
    let counts = context! { draft => count("DRAFT"), pending => count("PENDING_APPROVAL"), approved => count("APPROVED"), signed => count("SIGNED") };
    let docs: Vec<&ServiceDoc> = rows
        .iter()
        .filter(|r| status == "ALL" || r.status == status)
        .filter(|r| search.is_empty() || format!("{} {} {}", r.doc_number.clone().unwrap_or_default(), r.customer_code, r.customer_name).to_lowercase().contains(&search))
        .collect();
    page(&state, &headers, Some(&user), "staff/docs.html", context! { title => "Service documents", subtitle => "FAB · BA · SPK · BAA · BAST · PKS", docs, counts, status, search }).await
}

pub async fn staff_view(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let doc = load(&state, id).await?;
    let items = match doc.quotation_id {
        Some(q) => doc_items(&state.db, q).await?,
        None => Vec::new(),
    };
    let title = doc.doc_number.clone().unwrap_or_default();
    let label = kind_label(&doc.doc_kind);
    let children: Vec<ServiceDoc> = sqlx::query_as(&format!("{DOC_SQL} WHERE s.parent_id = $1 ORDER BY s.created_at")).bind(id).fetch_all(&state.db).await?;
    let invoices: Vec<(Uuid, String, String, i64, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT id, doc_number, status::text, total, due_date FROM billing_documents WHERE source_doc_id = $1 ORDER BY due_date NULLS LAST, created_at",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    let invoices: Vec<_> = invoices.into_iter().map(|(id, number, status, total, due)| context! { id, number, status, total, due }).collect();
    let work_orders = super::spk::for_ba(&state, id).await?;
    let technicians = if doc.doc_kind == "BA" && doc.status == "SIGNED" && user.caps.noc { super::spk::technicians(&state).await? } else { Vec::new() };
    page(
        &state,
        &headers,
        Some(&user),
        "doc_view.html",
        context! { title, subtitle => label, doc, items, staff => true, back => "/backend/docs", children, invoices, work_orders, technicians },
    )
    .await
}

pub async fn staff_save(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<DocForm>) -> AppResult<Response> {
    let back = format!("/backend/docs/{id}");
    let doc = load(&state, id).await?;
    let submitted = save_doc(&state, &doc, &f, &user, &back).await?;
    Ok(redirect_ok(&back, if submitted { "Submitted for approval." } else { "Saved." }))
}

#[derive(Deserialize)]
pub struct ReviewForm {
    action: String,
    #[serde(default)]
    note: String,
}

/// CTO or Direktur approves (PDF issued, customer asked to sign) or sends the form back with a note.
pub async fn staff_review(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<ReviewForm>) -> AppResult<Response> {
    let back = format!("/backend/docs/{id}");
    if !user.caps.approve {
        return Err(AppError::flash(back, "Documents are approved by the CTO or Direktur."));
    }
    let doc = load(&state, id).await?;
    if doc.status != "PENDING_APPROVAL" {
        return Err(AppError::flash(back, "This document is not awaiting approval."));
    }
    let note: String = f.note.trim().chars().take(1000).collect();
    let number = doc.doc_number.clone().unwrap_or_default();
    match f.action.as_str() {
        "approve" => {
            sqlx::query("UPDATE service_docs SET status = 'APPROVED', approved_by = $2, approved_at = now(), revision_note = NULL WHERE id = $1 AND status = 'PENDING_APPROVAL'")
                .bind(id)
                .bind(user.id)
                .execute(&state.db)
                .await?;
            audit(&state.db, Some(user.id), Some(&user.email), "doc.approved", "service_doc", Some(id), None).await?;
            let title = if doc.doc_kind == "BA" { "Berita Acara ready to sign" } else { "Subscription form ready to sign" };
            notify_user(&state, doc.customer_user_id, title, &number, &format!("/user/docs/{id}")).await?;
            Ok(redirect_ok(&back, "Approved. The customer has been asked to sign."))
        }
        "reject" => {
            if note.is_empty() {
                return Err(AppError::flash(back, "Write what must be corrected."));
            }
            sqlx::query("UPDATE service_docs SET status = 'DRAFT', revision_note = $2 WHERE id = $1 AND status = 'PENDING_APPROVAL'").bind(id).bind(&note).execute(&state.db).await?;
            audit(&state.db, Some(user.id), Some(&user.email), "doc.returned", "service_doc", Some(id), Some(serde_json::json!({ "note": note }))).await?;
            if doc.doc_kind == "BA" {
                notify_roles(&state, &["manager", "cto", "direktur"], "Berita Acara needs a correction", &format!("{number} · {note}"), &format!("/backend/docs/{id}")).await?;
            } else {
                notify_user(&state, doc.customer_user_id, "Subscription form needs a correction", &format!("{number} · {note}"), &format!("/user/docs/{id}")).await?;
            }
            Ok(redirect_ok(&back, "Sent back for correction."))
        }
        _ => Err(AppError::BadRequest("action".into())),
    }
}

pub async fn staff_sign(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, mp: Multipart) -> AppResult<Response> {
    let back = format!("/backend/docs/{id}");
    let doc = load(&state, id).await?;
    let f = read_multipart(mp, &back).await?;
    sign(&state, &doc, &f, "STAFF", &user, &back).await?;
    Ok(redirect_ok(&back, "Signed copy recorded on the customer's behalf."))
}

pub async fn staff_cancel(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let back = format!("/backend/docs/{id}");
    if !user.caps.approve {
        return Err(AppError::flash(back, "Documents are cancelled by the CTO or Direktur."));
    }
    let res = sqlx::query("UPDATE service_docs SET status = 'CANCELLED' WHERE id = $1 AND status <> 'SIGNED' AND status <> 'CANCELLED'").bind(id).execute(&state.db).await?;
    if res.rows_affected() != 1 {
        return Err(AppError::flash(back, "Signed or cancelled documents cannot be cancelled."));
    }
    audit(&state.db, Some(user.id), Some(&user.email), "doc.cancelled", "service_doc", Some(id), None).await?;
    Ok(redirect_ok(&back, "Document cancelled."))
}

// ───────────── Customer portal ─────────────

async fn my_doc(state: &AppState, user: &CurrentUser, id: Uuid) -> AppResult<ServiceDoc> {
    let doc = load(state, id).await?;
    if doc.customer_user_id != user.id || !customer_visible(&doc) {
        return Err(AppError::NotFound);
    }
    Ok(doc)
}

pub async fn client_view(State(state): State<AppState>, headers: HeaderMap, Client(user): Client, Path(id): Path<Uuid>) -> AppResult<Response> {
    let doc = my_doc(&state, &user, id).await?;
    let items = match doc.quotation_id {
        Some(q) => doc_items(&state.db, q).await?,
        None => Vec::new(),
    };
    let title = doc.doc_number.clone().unwrap_or_default();
    let label = kind_label(&doc.doc_kind);
    page(&state, &headers, Some(&user), "doc_view.html", context! { title, subtitle => label, doc, items, staff => false, back => "/user/contracts" }).await
}

pub async fn client_save(State(state): State<AppState>, Client(user): Client, Path(id): Path<Uuid>, Form(f): Form<DocForm>) -> AppResult<Response> {
    let back = format!("/user/docs/{id}");
    let doc = my_doc(&state, &user, id).await?;
    let submitted = save_doc(&state, &doc, &f, &user, &back).await?;
    Ok(redirect_ok(&back, if submitted { "Sent. We will check it and send it back for your signature." } else { "Saved." }))
}

pub async fn client_sign(State(state): State<AppState>, Client(user): Client, Path(id): Path<Uuid>, mp: Multipart) -> AppResult<Response> {
    let back = format!("/user/docs/{id}");
    let doc = my_doc(&state, &user, id).await?;
    let f = read_multipart(mp, &back).await?;
    sign(&state, &doc, &f, "PORTAL", &user, &back).await?;
    Ok(redirect_ok(&back, "Thank you — the document is signed."))
}

/// Service documents listed on the customer's contracts page.
pub async fn client_docs(state: &AppState, customer_id: Uuid) -> AppResult<Vec<ServiceDoc>> {
    Ok(sqlx::query_as(&format!("{DOC_SQL} WHERE s.customer_id = $1 AND s.status <> 'CANCELLED'
        AND NOT (s.doc_kind = 'BA' AND s.status IN ('DRAFT', 'PENDING_APPROVAL')) ORDER BY s.created_at DESC")).bind(customer_id).fetch_all(&state.db).await?)
}

// ───────────── Files ─────────────

fn staff_can_see(user: &CurrentUser) -> bool {
    user.caps.sales || user.caps.legal || user.caps.approve || user.caps.noc
}

/// PDF of a document: staff (sales/legal/approvers) any time; the customer once it is approved.
pub async fn pdf(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let doc = load(&state, id).await?;
    let allowed = if user.is_staff { staff_can_see(&user) } else { doc.customer_user_id == user.id && matches!(doc.status.as_str(), "APPROVED" | "SIGNED") };
    if !allowed {
        return Err(AppError::NotFound);
    }
    let lang = user.language.clone();
    let bytes = build_doc_pdf(&state, &doc, &lang).await?;
    let name: String = doc.doc_number.clone().unwrap_or_else(|| "document".into()).chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    Ok(pdf_response(bytes, &name))
}

/// The signed scan uploaded by the customer (or by staff on their behalf).
pub async fn signed_file(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let doc = load(&state, id).await?;
    if !(if user.is_staff { staff_can_see(&user) } else { doc.customer_user_id == user.id }) {
        return Err(AppError::NotFound);
    }
    let (path, mime, name): (Option<String>, Option<String>, Option<String>) =
        sqlx::query_as("SELECT signed_path, signed_mime, signed_original_name FROM service_docs WHERE id = $1").bind(id).fetch_one(&state.db).await?;
    let (Some(path), Some(mime)) = (path, mime) else { return Err(AppError::NotFound) };
    serve_file(&state, &path, &mime, &name.unwrap_or_else(|| "signed".into()), true).await
}

#[derive(sqlx::FromRow)]
struct CustomerData {
    customer_type: String,
    company_name: Option<String>,
    npwp_number: Option<String>,
    nib_number: Option<String>,
    kemenkumham_sk: Option<String>,
    director_name: Option<String>,
    director_ktp_number: Option<String>,
    full_name: Option<String>,
    ktp_number: Option<String>,
    address: Option<String>,
    phone: Option<String>,
    verified_email: String,
    customer_code: String,
}

async fn build_doc_pdf(state: &AppState, doc: &ServiceDoc, lang: &str) -> AppResult<Vec<u8>> {
    let t = |s: &str| i18n::tr_in(lang, s);
    let c: CustomerData = sqlx::query_as(
        "SELECT customer_type::text AS customer_type, company_name, npwp_number, nib_number, kemenkumham_sk, director_name, director_ktp_number,
                full_name, ktp_number, address, phone, verified_email, customer_code FROM customers WHERE id = $1",
    )
    .bind(doc.customer_id)
    .fetch_one(&state.db)
    .await?;
    let contacts: Vec<(String, String, String, Option<String>)> =
        sqlx::query_as("SELECT contact_type::text, name, email, phone FROM customer_contacts WHERE customer_id = $1 ORDER BY contact_type").bind(doc.customer_id).fetch_all(&state.db).await?;
    let quote: Option<BillingDoc> = match doc.quotation_id {
        Some(q) => sqlx::query_as(&format!("{DOC_SELECT} WHERE d.id = $1")).bind(q).fetch_optional(&state.db).await?,
        None => None,
    };
    let items = match doc.quotation_id {
        Some(q) => doc_items(&state.db, q).await?,
        None => Vec::new(),
    };
    let ent = c.customer_type == "ENT";
    let ba = doc.doc_kind == "BA";
    let opt = |v: &Option<String>| v.clone().unwrap_or_default();
    let mut customer_rows = vec![(t("Customer ID"), c.customer_code.clone())];
    if ba {
        customer_rows.push((t("Customer"), doc.customer_name.clone()));
    } else if ent {
        customer_rows.extend([
            (t("Company name"), opt(&c.company_name)),
            ("NPWP".to_string(), opt(&c.npwp_number)),
            ("NIB".to_string(), opt(&c.nib_number)),
            (t("Kemenkumham SK"), opt(&c.kemenkumham_sk)),
            (t("Director"), opt(&c.director_name)),
            (t("Director KTP number"), opt(&c.director_ktp_number)),
        ]);
    } else {
        customer_rows.extend([(t("Full name"), opt(&c.full_name)), (t("KTP number"), opt(&c.ktp_number))]);
    }
    customer_rows.extend([(t("Address"), opt(&c.address).replace('\n', ", ")), (t("Phone"), opt(&c.phone))]);
    if !ba {
        customer_rows.push(("Email".to_string(), c.verified_email.clone()));
    }
    let contact_rows: Vec<(String, String)> = contacts
        .iter()
        .map(|(kind, name, email, phone)| {
            let label = if kind == "BILLING" { t("Billing contact") } else { t("Technical contact") };
            (label, [Some(name.clone()), Some(email.clone()), phone.clone()].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "))
        })
        .collect();
    let site_rows = vec![
        (t("Installation address"), doc.field("install_address").replace('\n', ", ")),
        (t("Site contact"), doc.field("site_pic")),
        (t("Site contact phone"), doc.field("site_phone")),
    ];
    let quote_no = doc.quotation_number.clone().unwrap_or_default();
    let mut sections = vec![(t("Customer data"), customer_rows)];
    if !contact_rows.is_empty() && !ba {
        sections.push((t("Contacts"), contact_rows));
    }
    sections.push((t("Installation site"), site_rows));
    let fab_no = doc.parent_number.clone().unwrap_or_default();
    let mut ba_terms: Vec<String> = Vec::new();
    if ba {
        let dmy = |d: &str| NaiveDate::parse_from_str(d, "%Y-%m-%d").map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_else(|_| "-".into());
        let time = doc.field("install_time");
        sections.push((
            t("Installation schedule"),
            vec![(t("Date"), dmy(&doc.field("install_date"))), (t("Time"), if time.is_empty() { "-".into() } else { format!("{time} WIB") })],
        ));
        let otc_total: i64 = items.iter().filter(|i| i.line_kind != "MRC").map(|i| i.amount).sum();
        let pcts = otc_percents(&doc.field("otc_terms"), &doc.field("otc_custom")).unwrap_or_else(|_| vec![100]);
        let interval: i64 = doc.field("otc_interval").parse().ok().filter(|n| (1..=180).contains(n)).unwrap_or(30);
        let first = NaiveDate::parse_from_str(&doc.field("otc_due_date"), "%Y-%m-%d").ok();
        let mut rows = vec![(t("Installation fee (OTC)"), format!("{} {}", crate::render::format_idr(otc_total), if ent { t("before VAT") } else { String::new() }).trim().to_string())];
        let n = pcts.len();
        let mut used = 0_i64;
        for (i, p) in pcts.iter().enumerate() {
            let part = if i + 1 == n { otc_total - used } else { (otc_total * p + 50) / 100 };
            used += part;
            let due = first.map(|d| (d + Duration::days(interval * i as i64)).format("%d/%m/%Y").to_string()).unwrap_or_else(|| "-".into());
            let label = if n == 1 { t("Paid in full") } else { format!("{} {}/{} ({p}%)", t("Instalment"), i + 1, n) };
            rows.push((label, format!("{} · {} {due}", crate::render::format_idr(part), t("due"))));
        }
        sections.push((t("Installation payment"), rows));
        sections.push((t("Reference"), vec![(t("Subscription form"), fab_no.clone()), (t("Quotation"), quote_no.clone())]));
        let notes = doc.field("notes");
        ba_terms = vec![
            format!("{} {}.", t("This Berita Acara follows subscription form"), fab_no),
            t("Installation takes place on the schedule above; the customer gives the team access to the site."),
            t("The installation fee (OTC) is invoiced per the instalments above; monthly fees (MRC) are invoiced after the handover report (BAST) is signed."),
            t("Changes to the schedule are agreed in writing by both parties."),
        ];
        if !notes.is_empty() {
            ba_terms.push(format!("{} {notes}", t("Note:")));
        }
    } else {
        sections.push((t("Service"), vec![(t("Quotation"), quote_no.clone()), (t("Service line"), "Wise Network".to_string())]));
    }
    let mut totals = Vec::new();
    if let Some(q) = &quote {
        totals.push((t("Subtotal"), q.subtotal, false));
        if ent {
            totals.push((t("DPP (11/12)"), q.dpp, false));
            totals.push((t("PPN 12%"), q.vat, false));
        }
        totals.push((t("Total"), q.total, true));
    }
    let kind_name = |k: &str| match k {
        "MRC" => "MRC",
        "OTC" => "OTC",
        "JASA" => "Jasa",
        "PERANGKAT" => "Perangkat",
        _ => "-",
    };
    let fdoc = FormDoc {
        title: {
            let base = if ba { t("BERITA ACARA") } else { t("SUBSCRIPTION FORM") };
            if matches!(doc.status.as_str(), "DRAFT" | "PENDING_APPROVAL") { format!("{base} (DRAFT)") } else { base }
        },
        number: doc.doc_number.clone().unwrap_or_default(),
        line: Some("NETWORK".into()),
        issue_date: doc.approved_at.unwrap_or(doc.created_at).date_naive(),
        sections,
        // The BA carries the schedule and the OTC instalments; the full price list stays on the FAB and the quotation.
        items: if ba { Vec::new() } else { items.iter().map(|i| (kind_name(&i.line_kind).to_string(), i.description.clone(), i.quantity.normalize().to_string(), i.unit_price, i.amount)).collect() },
        totals: if ba { Vec::new() } else { totals },
        terms: if ba { ba_terms } else { vec![
            format!("{} {}.", t("This form is part of quotation"), quote_no),
            t("The customer confirms that the data above is correct."),
            t("Monthly fees (MRC) are invoiced after the handover report (BAST) is signed; installation (OTC) is paid on the date set in the Berita Acara."),
            t("The service is activated according to the schedule agreed in the Berita Acara (BA)."),
        ] },
        signers: vec![
            Signer {
                caption: t("Customer,"),
                org: doc.customer_name.clone(),
                name: doc.signed_name.clone().unwrap_or_else(|| if ent { opt(&c.director_name) } else { opt(&c.full_name) }),
                role: if ent { t("Director") } else { String::new() },
                stamp: ent,
                note: (!ent).then(|| t("Approved with the Agree button in the Wise Zone portal.")),
            },
            Signer { caption: t("Sincerely,"), org: BRAND_LEGAL.to_string(), name: String::new(), role: "CTO".into(), stamp: false, note: None },
        ],
    };
    let head = Letterhead::load(&state.db, &state.cfg).await?;
    let lang = lang.to_string();
    let bytes = tokio::task::spawn_blocking(move || {
        let _ = &lang;
        render_form(&fdoc, &head, &lang)
    })
    .await
    .map_err(|e| anyhow::anyhow!(e))?
    .map_err(|e| anyhow::anyhow!("pdf: {e}"))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::otc_percents;

    #[test]
    fn otc_instalments() {
        assert_eq!(otc_percents("FULL", ""), Ok(vec![100]));
        assert_eq!(otc_percents("HALF", ""), Ok(vec![50, 50]));
        assert_eq!(otc_percents("CUSTOM", "30, 70%"), Ok(vec![30, 70]));
        assert!(otc_percents("CUSTOM", "30,60").is_err());
        assert!(otc_percents("CUSTOM", "100").is_err());
        assert!(otc_percents("CUSTOM", "a,b").is_err());
        assert!(otc_percents("WEEKLY", "").is_err());
    }
}
