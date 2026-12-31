//! Data loaders and pages used by both the client and staff sides:
//! billing documents, tickets, monitors, overview charts, private files, notifications, account.

use crate::auth::{CurrentUser, MaybeUser};
use crate::error::{AppError, AppResult};
use crate::flash::{redirect, redirect_ok};
use crate::render::page;
use crate::security;
use crate::state::AppState;
use crate::util::audit;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};
use axum::Form;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use minijinja::context;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

// ───────────── Customer of the signed-in client ─────────────

#[derive(Serialize, sqlx::FromRow, Clone)]
pub struct MyCustomer {
    pub id: Uuid,
    pub customer_code: String,
    pub customer_type: String,
    pub status: String,
    pub company_name: Option<String>,
    pub npwp_number: Option<String>,
    pub nib_number: Option<String>,
    pub kemenkumham_sk: Option<String>,
    pub director_name: Option<String>,
    pub full_name: Option<String>,
    pub ktp_number: Option<String>,
    pub verified_email: String,
    pub rejection_reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub async fn my_customer(db: &PgPool, user_id: Uuid) -> AppResult<Option<MyCustomer>> {
    Ok(sqlx::query_as(
        "SELECT id, customer_code, customer_type::text AS customer_type, status::text AS status, company_name, npwp_number, nib_number,
                kemenkumham_sk, director_name, full_name, ktp_number, verified_email, rejection_reason, created_at
         FROM customers WHERE user_id = $1 AND archived_at IS NULL",
    )
    .bind(user_id)
    .fetch_optional(db)
    .await?)
}

// ───────────── Billing documents ─────────────

#[derive(Serialize, sqlx::FromRow, Clone)]
pub struct BillingDoc {
    pub id: Uuid,
    pub doc_type: String,
    pub doc_number: Option<String>,
    pub status: String,
    pub issue_date: NaiveDate,
    pub due_date: Option<NaiveDate>,
    pub subtotal: i64,
    pub dpp: i64,
    pub vat: i64,
    pub stamp_duty: i64,
    pub total: i64,
    pub notes: Option<String>,
    pub revision_note: Option<String>,
    pub is_recurring: bool,
    pub created_at: DateTime<Utc>,
    /// `None` for a quotation addressed to a prospect (no customer account yet).
    pub customer_id: Option<Uuid>,
    pub customer_code: Option<String>,
    pub customer_type: String,
    pub customer_name: String,
    pub service_line: Option<String>,
    pub paid_at: Option<DateTime<Utc>>,
    pub prospect_id: Option<Uuid>,
    pub sent_at: Option<DateTime<Utc>>,
    pub accepted_at: Option<DateTime<Utc>>,
    pub accepted_via: Option<String>,
    pub accepted_name: Option<String>,
    /// Boleh DP 70% + 30% saat dikirim (kurir kami, Jabodetabek / Jawa Barat).
    pub dp70_allowed: bool,
    pub install_days: Option<i16>,
    pub work_months: Option<i16>,
    pub install_date: Option<chrono::NaiveDate>,
    pub bill_period: Option<String>,
}

pub const DOC_SELECT: &str = "SELECT d.id, d.doc_type::text AS doc_type, d.doc_number, d.status::text AS status, d.issue_date, d.due_date,
        d.subtotal, d.dpp, d.vat, d.stamp_duty, d.total, d.notes, d.revision_note, d.is_recurring, d.created_at,
        c.id AS customer_id, c.customer_code, COALESCE(c.customer_type, pr.customer_type)::text AS customer_type,
        COALESCE(c.company_name, c.full_name, pr.name, c.customer_code) AS customer_name,
        d.service_line::text AS service_line, d.paid_at, d.prospect_id, d.sent_at, d.accepted_at, d.accepted_via, d.accepted_name, d.dp70_allowed, d.install_days, d.work_months, d.install_date, d.bill_period
     FROM billing_documents d LEFT JOIN customers c ON c.id = d.customer_id LEFT JOIN prospects pr ON pr.id = d.prospect_id";

pub fn doc_label(t: &str) -> &'static str {
    match t {
        "QUO" => "Quotation",
        "INV" => "Invoice",
        "PO" => "Purchase Order",
        "FMO" => "Form Order",
        _ => "Receipt",
    }
}

#[derive(Serialize, sqlx::FromRow)]
pub struct BillingItem {
    pub description: String,
    pub quantity: rust_decimal::Decimal,
    pub unit_price: i64,
    pub amount: i64,
    pub line_kind: String,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Attachment {
    pub id: Uuid,
    pub kind: String,
    pub original_name: String,
    pub file_size: i64,
    pub created_at: DateTime<Utc>,
    pub status: String,
    pub review_note: Option<String>,
    pub reviewed_at: Option<DateTime<Utc>>,
}

pub async fn doc_items(db: &PgPool, id: Uuid) -> AppResult<Vec<BillingItem>> {
    Ok(sqlx::query_as("SELECT description, quantity, unit_price, amount, line_kind::text AS line_kind FROM billing_items WHERE document_id = $1 ORDER BY sort_order").bind(id).fetch_all(db).await?)
}

pub async fn doc_attachments(db: &PgPool, id: Uuid) -> AppResult<Vec<Attachment>> {
    Ok(sqlx::query_as("SELECT id, kind::text AS kind, original_name, file_size, created_at, status::text AS status, review_note, reviewed_at FROM billing_attachments WHERE document_id = $1 ORDER BY created_at")
        .bind(id)
        .fetch_all(db)
        .await?)
}

#[derive(Serialize, sqlx::FromRow)]
pub struct TaxInvoice {
    pub nsfp: String,
    pub original_name: String,
    pub file_size: i64,
    pub created_at: DateTime<Utc>,
}

pub async fn tax_invoice(db: &PgPool, id: Uuid) -> AppResult<Option<TaxInvoice>> {
    Ok(sqlx::query_as("SELECT nsfp, original_name, file_size, created_at FROM tax_invoices WHERE document_id = $1").bind(id).fetch_optional(db).await?)
}

// ───────────── Tickets ─────────────

#[derive(Serialize, sqlx::FromRow, Clone)]
pub struct Ticket {
    pub id: Uuid,
    pub ticket_no: Option<String>,
    pub category: String,
    pub subject: String,
    pub description: Option<String>,
    pub details: serde_json::Value,
    pub has_attachment: bool,
    pub status: String,
    pub priority: String,
    pub epass_code: Option<String>,
    pub created_at: DateTime<Utc>,
    pub customer_id: Uuid,
    pub customer_code: String,
    pub customer_name: String,
    pub service_id: Option<Uuid>,
    pub service_code: Option<String>,
    pub service_name: Option<String>,
}

pub const TICKET_SELECT: &str = "SELECT t.id, t.ticket_no, t.category::text AS category, t.subject, t.description, t.details,
        t.attachment_path IS NOT NULL AS has_attachment, t.status::text AS status, t.priority, t.epass_code, t.created_at,
        c.id AS customer_id, c.customer_code, COALESCE(c.company_name, c.full_name, c.customer_code) AS customer_name,
        t.service_id, s.service_code, s.service_name
     FROM tickets t JOIN customers c ON c.id = t.customer_id LEFT JOIN user_services s ON s.id = t.service_id";

#[derive(Serialize, sqlx::FromRow)]
pub struct TicketMessage {
    pub id: Uuid,
    pub body: String,
    pub is_staff: bool,
    pub created_at: DateTime<Utc>,
    #[sqlx(default)]
    pub author: Option<String>,
    #[sqlx(default)]
    pub attachment_name: Option<String>,
}

pub async fn ticket_messages(db: &PgPool, id: Uuid) -> AppResult<Vec<TicketMessage>> {
    Ok(sqlx::query_as("SELECT m.id, m.body, m.is_staff, m.created_at, COALESCE(NULLIF(u.full_name, ''), u.email) AS author, CASE WHEN m.attachment_path IS NOT NULL THEN COALESCE(m.attachment_name, 'attachment') END AS attachment_name FROM ticket_messages m LEFT JOIN users u ON u.id = m.author_id WHERE m.ticket_id = $1 ORDER BY m.created_at").bind(id).fetch_all(db).await?)
}

pub fn ticket_category_label(c: &str) -> &'static str {
    match c {
        "GENERAL" => "General",
        "TECHNICAL" => "Technical support",
        "VISIT_DC" => "Visit Data Center",
        "GOODS_IN" => "Goods In",
        "GOODS_OUT" => "Goods Out",
        "REACTIVATION" => "Re-activation",
        _ => "Billing",
    }
}

pub const TICKET_FIELDS: &[(&str, &[&str])] = &[
    ("VISIT_DC", &["visitors", "identity_numbers", "schedule"]),
    ("GOODS_IN", &["device_type", "brand_model", "serial_number", "rack_u"]),
    ("GOODS_OUT", &["withdrawal_details", "serial_number", "removal_date"]),
];

pub fn field_label(k: &str) -> &str {
    match k {
        "visitors" => "Visitor names",
        "identity_numbers" => "Identity numbers (KTP)",
        "schedule" => "Visit schedule",
        "device_type" => "Device type",
        "brand_model" => "Brand / model",
        "serial_number" => "Serial number",
        "rack_u" => "Rack U space",
        "withdrawal_details" => "Withdrawal details",
        "removal_date" => "Target removal date",
        other => other,
    }
}

pub fn detail_rows(details: &serde_json::Value) -> Vec<(String, String)> {
    details
        .as_object()
        .map(|o| o.iter().map(|(k, v)| (field_label(k).to_string(), v.as_str().unwrap_or("").to_string())).collect())
        .unwrap_or_default()
}

/// Adds a reply to a ticket; `file` is an optional attachment (PDF/JPG/PNG) checked by the storage layer.
pub async fn post_reply(state: &crate::state::AppState, ticket_id: Uuid, user: &CurrentUser, body: &str, file: Option<&crate::storage::Upload>, back: &str) -> AppResult<()> {
    let body = body.trim();
    if (body.is_empty() && file.is_none()) || body.chars().count() > 4000 {
        return Err(AppError::flash(back, "Write a reply (max 4000 characters)."));
    }
    let stored = match file {
        Some(f) => Some(state.storage.save(user.id, f).await.map_err(|m| AppError::flash(back, m))?),
        None => None,
    };
    let name: Option<String> = file.map(|f| f.file_name.chars().filter(|c| !c.is_control()).take(120).collect());
    let res = sqlx::query("INSERT INTO ticket_messages (ticket_id, author_id, is_staff, body, attachment_path, attachment_mime, attachment_name) VALUES ($1, $2, $3, $4, $5, $6, $7)")
        .bind(ticket_id)
        .bind(user.id)
        .bind(user.is_staff)
        .bind(if body.is_empty() { "(lampiran)" } else { body })
        .bind(stored.as_ref().map(|s| s.path.clone()))
        .bind(stored.as_ref().map(|s| s.kind.mime()))
        .bind(name)
        .execute(&state.db)
        .await;
    if let Err(e) = res {
        if let Some(s) = &stored {
            state.storage.remove(&s.path).await;
        }
        return Err(crate::error::guard_to_flash(e.into(), back));
    }
    Ok(())
}

/// A reply's attachment: staff with NOC access, or the ticket's customer.
pub async fn file_ticket_reply(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let (customer_id, path, mime, name): (Uuid, Option<String>, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT t.customer_id, m.attachment_path, m.attachment_mime, m.attachment_name FROM ticket_messages m JOIN tickets t ON t.id = m.ticket_id WHERE m.id = $1",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;
    ensure_access(&state, &user, customer_id, user.caps.noc).await?;
    let path = path.ok_or(AppError::NotFound)?;
    let stem = name.as_deref().and_then(|n| n.rsplit_once('.').map(|x| x.0.to_string()).or(Some(n.to_string()))).unwrap_or_else(|| "attachment".into());
    serve_file(&state, &path, mime.as_deref().unwrap_or("application/pdf"), &stem, true).await
}

// ───────────── Network monitors ─────────────

#[derive(Serialize, Clone)]
pub struct Beat {
    pub status: String,
    pub latency_ms: Option<f64>,
    pub checked_at: DateTime<Utc>,
}

#[derive(Serialize, Clone)]
pub struct MonitorView {
    pub id: Uuid,
    pub name: String,
    pub location: Option<String>,
    pub category: String,
    pub status: String,
    pub last_latency_ms: Option<f64>,
    pub last_checked_at: Option<DateTime<Utc>>,
    pub kuma_monitor_id: Option<i32>,
    pub is_active: bool,
    pub uptime24h: Option<f64>,
    pub avg_latency24h: Option<f64>,
    pub beats: Vec<Option<Beat>>,
    pub customer_count: i64,
}

#[derive(sqlx::FromRow)]
pub struct MonitorRow {
    pub id: Uuid,
    pub name: String,
    pub location: Option<String>,
    pub category: String,
    pub status: String,
    pub last_latency_ms: Option<f64>,
    pub last_checked_at: Option<DateTime<Utc>>,
    pub kuma_monitor_id: Option<i32>,
    pub is_active: bool,
    pub customer_count: i64,
}

pub const MONITOR_SELECT: &str = "SELECT m.id, m.name, m.location, m.category, m.status::text AS status, m.last_latency_ms, m.last_checked_at,
        m.kuma_monitor_id, m.is_active, (SELECT count(*) FROM monitor_assignments a WHERE a.monitor_id = m.id) AS customer_count
     FROM network_monitors m";

const BEATS_SHOWN: usize = 48;

#[derive(sqlx::FromRow)]
struct BeatRow {
    monitor_id: Uuid,
    status: String,
    latency_ms: Option<f64>,
    checked_at: DateTime<Utc>,
}

pub async fn build_monitor_views(db: &PgPool, monitors: Vec<MonitorRow>) -> AppResult<Vec<MonitorView>> {
    if monitors.is_empty() {
        return Ok(vec![]);
    }
    let ids: Vec<Uuid> = monitors.iter().map(|m| m.id).collect();
    // Per-monitor window (the original capped all monitors at 5000 rows total, starving later monitors).
    let beats: Vec<BeatRow> = sqlx::query_as(
        "SELECT monitor_id, status::text AS status, latency_ms, checked_at FROM monitor_heartbeats
         WHERE monitor_id = ANY($1) AND checked_at >= now() - interval '24 hours' ORDER BY checked_at DESC",
    )
    .bind(&ids)
    .fetch_all(db)
    .await?;
    Ok(monitors
        .into_iter()
        .map(|m| {
            let own: Vec<&BeatRow> = beats.iter().filter(|b| b.monitor_id == m.id).collect();
            let counted: Vec<&&BeatRow> = own.iter().filter(|b| b.status != "MAINTENANCE" && b.status != "PENDING").collect();
            let up = counted.iter().filter(|b| b.status == "UP" || b.status == "DEGRADED").count();
            let lats: Vec<f64> = own.iter().filter_map(|b| b.latency_ms).collect();
            let mut shown: Vec<Option<Beat>> =
                own.iter().take(BEATS_SHOWN).rev().map(|b| Some(Beat { status: b.status.clone(), latency_ms: b.latency_ms, checked_at: b.checked_at })).collect();
            let pad = BEATS_SHOWN.saturating_sub(shown.len());
            let mut padded = vec![None; pad];
            padded.append(&mut shown);
            MonitorView {
                id: m.id,
                name: m.name,
                location: m.location,
                category: m.category,
                status: m.status,
                last_latency_ms: m.last_latency_ms,
                last_checked_at: m.last_checked_at,
                kuma_monitor_id: m.kuma_monitor_id,
                is_active: m.is_active,
                uptime24h: (!counted.is_empty()).then(|| up as f64 / counted.len() as f64 * 100.0),
                avg_latency24h: (!lats.is_empty()).then(|| lats.iter().sum::<f64>() / lats.len() as f64),
                beats: padded,
                customer_count: m.customer_count,
            }
        })
        .collect())
}

// ───────────── Overview charts (KPIs + 6-month invoiced vs paid) ─────────────

#[derive(Serialize)]
pub struct MonthBar {
    pub label: String,
    pub invoiced: i64,
    pub paid: i64,
    pub invoiced_pct: f64,
    pub paid_pct: f64,
}

#[derive(Serialize)]
pub struct Overview {
    pub verified: i64,
    pub pending: i64,
    pub outstanding: i64,
    pub paid_total: i64,
    pub invoice_count: i64,
    pub open_tickets: i64,
    pub ticket_total: i64,
    pub monitors_up: i64,
    pub monitors_total: i64,
    pub months: Vec<MonthBar>,
    pub ticket_categories: Vec<(String, i64)>,
}

/// `customer`: Some(id) for a client's own figures, None for the whole company.
pub async fn overview(db: &PgPool, customer: Option<Uuid>) -> AppResult<Overview> {
    let inv: Vec<(String, i64, NaiveDate)> = sqlx::query_as(
        "SELECT status::text, total, issue_date FROM billing_documents
         WHERE doc_type = 'INV' AND status IN ('APPROVED','SENT','PAID') AND ($1::uuid IS NULL OR customer_id = $1)",
    )
    .bind(customer)
    .fetch_all(db)
    .await?;
    let tickets: Vec<(String, String)> =
        sqlx::query_as("SELECT category::text, status::text FROM tickets WHERE ($1::uuid IS NULL OR customer_id = $1)").bind(customer).fetch_all(db).await?;
    let monitors: Vec<String> = match customer {
        None => sqlx::query_scalar("SELECT status::text FROM network_monitors WHERE is_active").fetch_all(db).await?,
        Some(c) => {
            sqlx::query_scalar(
                "SELECT m.status::text FROM network_monitors m JOIN monitor_assignments a ON a.monitor_id = m.id WHERE m.is_active AND a.customer_id = $1",
            )
            .bind(c)
            .fetch_all(db)
            .await?
        }
    };
    let (verified, pending): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE status = 'VERIFIED' AND archived_at IS NULL), count(*) FILTER (WHERE status = 'PENDING_VERIFICATION' AND archived_at IS NULL) FROM customers",
    )
    .fetch_one(db)
    .await?;

    let today = (Utc::now() + chrono::Duration::hours(7)).date_naive();
    let mut months: Vec<(i32, u32, MonthBar)> = (0..6)
        .map(|i| {
            let back = 5 - i;
            let total = today.year() * 12 + today.month0() as i32 - back;
            let (y, m) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
            let label = NaiveDate::from_ymd_opt(y, m, 1).unwrap().format("%b").to_string();
            (y, m, MonthBar { label, invoiced: 0, paid: 0, invoiced_pct: 0.0, paid_pct: 0.0 })
        })
        .collect();
    let mut outstanding = 0;
    let mut paid_total = 0;
    for (status, total, issue) in &inv {
        if status == "PAID" {
            paid_total += total;
        } else {
            outstanding += total;
        }
        if let Some((_, _, bar)) = months.iter_mut().find(|(y, m, _)| *y == issue.year() && *m == issue.month()) {
            bar.invoiced += total;
            if status == "PAID" {
                bar.paid += total;
            }
        }
    }
    let max = months.iter().map(|(_, _, b)| b.invoiced).max().unwrap_or(0).max(1) as f64;
    for (_, _, b) in months.iter_mut() {
        b.invoiced_pct = b.invoiced as f64 / max * 100.0;
        b.paid_pct = b.paid as f64 / max * 100.0;
    }
    let mut cats: std::collections::BTreeMap<String, i64> = Default::default();
    for (c, _) in &tickets {
        *cats.entry(ticket_category_label(c).to_string()).or_default() += 1;
    }
    Ok(Overview {
        verified,
        pending,
        outstanding,
        paid_total,
        invoice_count: inv.len() as i64,
        open_tickets: tickets.iter().filter(|(_, s)| s == "OPEN" || s == "IN_PROGRESS").count() as i64,
        ticket_total: tickets.len() as i64,
        monitors_up: monitors.iter().filter(|s| *s == "UP").count() as i64,
        monitors_total: monitors.len() as i64,
        months: months.into_iter().map(|(_, _, b)| b).collect(),
        ticket_categories: cats.into_iter().collect(),
    })
}

// ───────────── Private files (access checked per record) ─────────────

pub async fn serve_file(state: &AppState, path: &str, mime: &str, name: &str, inline: bool) -> AppResult<Response> {
    let bytes = state.storage.read(path).await?;
    let safe: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ')).collect();
    let disp = format!("{}; filename=\"{}\"", if inline { "inline" } else { "attachment" }, if safe.is_empty() { "file".into() } else { safe });
    Ok((
        [
            (header::CONTENT_TYPE, mime.to_string()),
            (header::CONTENT_DISPOSITION, disp),
            (header::CACHE_CONTROL, "private, no-store".to_string()),
            (header::HeaderName::from_static("x-content-type-options"), "nosniff".to_string()),
        ],
        bytes,
    )
        .into_response())
}

/// Clients may only open files of their own customer record; staff may open any.
/// Customers reach only their own files; staff only files of an area their role covers (`staff_ok`).
async fn ensure_access(state: &AppState, user: &CurrentUser, customer_id: Uuid, staff_ok: bool) -> AppResult<()> {
    if user.is_staff {
        return if staff_ok { Ok(()) } else { Err(AppError::NotFound) };
    }
    match my_customer(&state.db, user.id).await? {
        Some(c) if c.id == customer_id => Ok(()),
        _ => Err(AppError::NotFound),
    }
}

pub async fn file_legal(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let (customer_id, path, mime, name): (Uuid, String, String, String) =
        sqlx::query_as("SELECT customer_id, storage_path, mime_type, original_name FROM legal_documents WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or(AppError::NotFound)?;
    ensure_access(&state, &user, customer_id, user.caps.customers || user.caps.legal).await?;
    serve_file(&state, &path, &mime, &name, true).await
}

pub async fn file_attachment(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let (customer_id, path, mime, name): (Option<Uuid>, String, String, String) =
        sqlx::query_as("SELECT customer_id, storage_path, mime_type, original_name FROM billing_attachments WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or(AppError::NotFound)?;
    // Prospect uploads (no customer yet) are staff-only.
    let staff_ok = user.caps.finance || user.caps.sales;
    match customer_id {
        Some(c) => ensure_access(&state, &user, c, staff_ok).await?,
        None if user.is_staff && staff_ok => {}
        None => return Err(AppError::NotFound),
    }
    serve_file(&state, &path, &mime, &name, true).await
}

/// Faktur pajak (kunci: id dokumen tagihan) - pelanggan pemilik atau staf keuangan.
pub async fn file_tax_invoice(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let (customer_id, path, name): (Uuid, String, String) = sqlx::query_as(
        "SELECT d.customer_id, t.storage_path, t.original_name FROM tax_invoices t JOIN billing_documents d ON d.id = t.document_id WHERE t.document_id = $1",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;
    ensure_access(&state, &user, customer_id, user.caps.finance).await?;
    serve_file(&state, &path, "application/pdf", &name, true).await
}

pub async fn file_ticket(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let (customer_id, path, mime, no): (Uuid, Option<String>, Option<String>, Option<String>) =
        sqlx::query_as("SELECT customer_id, attachment_path, attachment_mime, ticket_no FROM tickets WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or(AppError::NotFound)?;
    ensure_access(&state, &user, customer_id, user.caps.noc).await?;
    let path = path.ok_or(AppError::NotFound)?;
    // Migrated tickets have no stored MIME type: derive it from the validated extension.
    let mime = mime.unwrap_or_else(|| {
        match path.rsplit('.').next().map(|e| e.to_ascii_lowercase()).as_deref() {
            Some("png") => "image/png",
            Some("jpg") | Some("jpeg") => "image/jpeg",
            _ => "application/pdf",
        }
        .to_string()
    });
    serve_file(&state, &path, &mime, &format!("{}-attachment", no.unwrap_or_default()), true).await
}

/// Announcement attachment: staff always; customers only once the announcement is published.
pub async fn file_announcement(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let (path, mime, name, published): (String, String, String, bool) = sqlx::query_as(
        "SELECT f.file_path, f.mime_type, f.original_name, a.is_published FROM announcement_files f JOIN announcements a ON a.id = f.announcement_id WHERE f.id = $1",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;
    if !(user.is_staff && !user.caps.investor) && !(!user.is_staff && published) {
        return Err(AppError::NotFound);
    }
    serve_file(&state, &path, &mime, &name, true).await
}

pub async fn file_contract(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let (customer_id, path, mime): (Uuid, String, String) = sqlx::query_as("SELECT customer_id, file_path, mime_type FROM contracts WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;
    ensure_access(&state, &user, customer_id, user.caps.legal).await?;
    serve_file(&state, &path, &mime, "contract", true).await
}

#[derive(Serialize, sqlx::FromRow)]
pub struct ContractRow {
    pub id: Uuid,
    pub title: String,
    pub contract_type: String,
    pub mime_type: String,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub created_at: DateTime<Utc>,
    pub customer_id: Uuid,
    pub customer_code: String,
    pub customer_name: String,
}

pub const CONTRACT_SELECT: &str = "SELECT k.id, k.title, k.contract_type, k.mime_type, k.start_date, k.end_date, k.created_at,
        c.id AS customer_id, c.customer_code, COALESCE(c.company_name, c.full_name, c.customer_code) AS customer_name
     FROM contracts k JOIN customers c ON c.id = k.customer_id";

/// Confidential viewer: identity watermark over the document, no download control.
pub async fn contract_viewer(state: &AppState, headers: &HeaderMap, user: &CurrentUser, id: Uuid, back: &str) -> AppResult<Response> {
    let c: ContractRow =
        sqlx::query_as(&format!("{CONTRACT_SELECT} WHERE k.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    ensure_access(state, user, c.customer_id, user.caps.legal).await?;
    let stamp = format!(
        "CONFIDENTIAL | PT ARTA TELETAMA TEKNOLOGI | {} | {}",
        user.email,
        (Utc::now() + Duration::hours(state.cfg.tz_offset_hours as i64)).format("%d/%m/%Y %H:%M")
    );
    page(state, headers, Some(user), "contract_view.html", context! { contract => c, stamp, back }).await
}

// ───────────── Notifications ─────────────

#[derive(Deserialize)]
pub struct NotifQuery {
    tab: Option<String>,
}

pub async fn notifications_page(State(state): State<AppState>, headers: HeaderMap, user: CurrentUser, Query(q): Query<NotifQuery>) -> AppResult<Response> {
    #[derive(Serialize, sqlx::FromRow)]
    struct N {
        id: Uuid,
        title: String,
        body: Option<String>,
        link: Option<String>,
        read_at: Option<DateTime<Utc>>,
        created_at: DateTime<Utc>,
        /// Title and body as shown (translated, status codes as words) - for the app.
        #[sqlx(default)]
        title_text: String,
        #[sqlx(default)]
        body_text: Option<String>,
    }
    let unread_only = q.tab.as_deref() == Some("unread");
    let lang = crate::i18n::resolve(&headers, Some(user.language.as_str()));
    let mut all: Vec<N> = sqlx::query_as(
        "SELECT id, title, body, link, read_at, created_at FROM notifications WHERE user_id = $1 AND (NOT $2 OR read_at IS NULL) ORDER BY created_at DESC LIMIT 200",
    )
    .bind(user.id)
    .bind(unread_only)
    .fetch_all(&state.db)
    .await?;
    for n in &mut all {
        n.title_text = crate::render::title_words(&crate::render::status_words_in(lang, &crate::i18n::tr_in(lang, &n.title)));
        n.body_text = n.body.as_deref().map(|b| crate::render::status_words_in(lang, &crate::i18n::tr_in(lang, b)));
    }
    let total: i64 = sqlx::query_scalar("SELECT LEAST(count(*), 200) FROM notifications WHERE user_id = $1").bind(user.id).fetch_one(&state.db).await?;
    let unread_total: i64 = sqlx::query_scalar("SELECT count(*) FROM notifications WHERE user_id = $1 AND read_at IS NULL").bind(user.id).fetch_one(&state.db).await?;
    page(
        &state,
        &headers,
        Some(&user),
        "notifications.html",
        context! { all, unread_only, unread_total, total, title => "Notifications", subtitle => "Latest 200 updates" },
    )
    .await
}

pub async fn notifications_read_all(State(state): State<AppState>, headers: HeaderMap, user: CurrentUser) -> AppResult<Response> {
    sqlx::query("UPDATE notifications SET read_at = now() WHERE user_id = $1 AND read_at IS NULL").bind(user.id).execute(&state.db).await?;
    let back = headers
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .and_then(|r| r.find("://").and_then(|i| r[i + 3..].find('/').map(|j| r[i + 3 + j..].to_string())))
        .filter(|p| p.starts_with('/') && !p.starts_with("//"))
        .unwrap_or_else(|| "/".into());
    Ok(redirect(&back))
}

/// Opens a notification's link after marking it read.
pub async fn notification_open(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let link: Option<Option<String>> = sqlx::query_scalar("UPDATE notifications SET read_at = COALESCE(read_at, now()) WHERE id = $1 AND user_id = $2 RETURNING link")
        .bind(id)
        .bind(user.id)
        .fetch_optional(&state.db)
        .await?;
    let fallback = if user.is_staff { "/backend/dashboard" } else { "/user/dashboard" };
    let target = link.flatten().filter(|l| l.starts_with('/') && !l.starts_with("//")).unwrap_or_else(|| fallback.into());
    // Customer links pointed at /user/* in the original even for staff; route staff to their side.
    let target = if user.is_staff && target.starts_with("/user/") { fallback.to_string() } else { target };
    Ok(redirect(&target))
}

// ───────────── Own account: change password ─────────────

#[derive(Deserialize)]
pub struct AccountQuery {
    setup: Option<String>,
}

pub async fn account_page(State(state): State<AppState>, headers: HeaderMap, user: CurrentUser, Query(q): Query<AccountQuery>) -> AppResult<Response> {
    let (secret, email_notifications, recovery_left, totp_since): (Option<String>, bool, i64, Option<chrono::DateTime<chrono::Utc>>) = sqlx::query_as(
        "SELECT totp_secret, email_notifications, (SELECT count(*) FROM user_recovery_codes r WHERE r.user_id = u.id AND r.used_at IS NULL), totp_enabled_at FROM users u WHERE id = $1",
    )
    .bind(user.id)
    .fetch_one(&state.db)
    .await?;
    let has_signature: bool = sqlx::query_scalar("SELECT signature_path IS NOT NULL FROM users WHERE id = $1").bind(user.id).fetch_one(&state.db).await?;
    let setup = (!user.totp_enabled && q.setup.is_some()).then(|| secret.clone()).flatten();
    let (qr, uri) = match &setup {
        Some(sec) => {
            let uri = security::otpauth_uri(sec, &user.email);
            (security::qr_svg(&uri), uri)
        }
        None => (String::new(), String::new()),
    };
    // Customers: company profile, verification level, contacts and documents for the app's account page.
    let company: Option<serde_json::Value> = if user.is_staff {
        None
    } else {
        sqlx::query_scalar(
            "SELECT json_build_object(
                'company_name', COALESCE(c.company_name, c.full_name), 'customer_code', c.customer_code, 'customer_type', c.customer_type::text,
                'status', c.status::text, 'npwp', c.npwp_number, 'address', c.address, 'city', c.city, 'province', c.province, 'postal_code', c.postal_code,
                'phone', c.phone, 'level', customer_verification_level(c.id),
                'contacts', COALESCE((SELECT json_agg(json_build_object('contact_type', k.contact_type::text, 'name', k.name, 'email', k.email, 'phone', k.phone, 'position', k.position) ORDER BY k.contact_type)
                    FROM customer_contacts k WHERE k.customer_id = c.id), '[]'::json),
                'documents', COALESCE((SELECT json_agg(json_build_object('doc_type', d.doc_type::text, 'original_name', d.original_name, 'file_size', d.file_size, 'status', d.status::text, 'review_note', d.review_note) ORDER BY d.created_at)
                    FROM legal_documents d WHERE d.customer_id = c.id), '[]'::json))
             FROM customers c WHERE c.user_id = $1",
        )
        .bind(user.id)
        .fetch_optional(&state.db)
        .await?
    };
    page(
        &state,
        &headers,
        Some(&user),
        "account.html",
        context! {
            title => "My Account", subtitle => user.email.clone(), setup, qr, uri, email_notifications, recovery_left, has_signature, totp_since, company,
            smtp => crate::settings::noreply_configured(&state), require_2fa => state.cfg.require_staff_2fa && user.is_staff,
        },
    )
    .await
}

/// Starts 2FA setup with a fresh secret (not active until confirmed with a valid code).
pub async fn twofa_start(State(state): State<AppState>, user: CurrentUser) -> AppResult<Response> {
    if user.totp_enabled {
        return Err(AppError::flash("/account", "Two-factor authentication is already on."));
    }
    sqlx::query("UPDATE users SET totp_secret = $2 WHERE id = $1 AND totp_enabled_at IS NULL").bind(user.id).bind(security::new_totp_secret()).execute(&state.db).await?;
    Ok(redirect("/account?setup=1#twofa"))
}

#[derive(Deserialize)]
pub struct CodeForm {
    code: String,
}

pub async fn twofa_confirm(State(state): State<AppState>, headers: HeaderMap, user: CurrentUser, Form(f): Form<CodeForm>) -> AppResult<Response> {
    let secret: Option<String> = sqlx::query_scalar("SELECT totp_secret FROM users WHERE id = $1 AND totp_enabled_at IS NULL").bind(user.id).fetch_one(&state.db).await?;
    let Some(step) = secret.as_deref().and_then(|s| security::totp_check(s, &f.code, security::totp_step_now())) else {
        return Err(AppError::flash("/account?setup=1#twofa", "That code does not match. Check the time on your phone and try again."));
    };
    let codes = security::recovery_codes();
    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE users SET totp_enabled_at = now(), totp_last_step = $2 WHERE id = $1").bind(user.id).bind(step as i64).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM user_recovery_codes WHERE user_id = $1").bind(user.id).execute(&mut *tx).await?;
    for c in &codes {
        sqlx::query("INSERT INTO user_recovery_codes (user_id, code_hash) VALUES ($1, $2)").bind(user.id).bind(security::sha256_hex(c)).execute(&mut *tx).await?;
    }
    audit(&mut *tx, Some(user.id), Some(&user.email), "2FA_ENABLED", "user", Some(user.id), None).await?;
    tx.commit().await?;
    page(&state, &headers, Some(&user), "recovery_codes.html", context! { title => "Recovery Codes", subtitle => "Shown only once", codes }).await
}

#[derive(Deserialize)]
pub struct DisableForm {
    password: String,
}

pub async fn twofa_disable(State(state): State<AppState>, user: CurrentUser, Form(f): Form<DisableForm>) -> AppResult<Response> {
    if state.cfg.require_staff_2fa && user.is_staff {
        return Err(AppError::flash("/account", "Two-factor authentication is required for staff accounts."));
    }
    let hash: Option<String> = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1").bind(user.id).fetch_one(&state.db).await?;
    if !security::verify_password(f.password, hash).await {
        return Err(AppError::flash("/account", "Your password is wrong."));
    }
    sqlx::query("UPDATE users SET totp_secret = NULL, totp_enabled_at = NULL, totp_last_step = NULL WHERE id = $1").bind(user.id).execute(&state.db).await?;
    sqlx::query("DELETE FROM user_recovery_codes WHERE user_id = $1").bind(user.id).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "2FA_DISABLED", "user", Some(user.id), None).await?;
    Ok(redirect_ok("/account", "Two-factor authentication turned off."))
}

/// New recovery codes (password required): the old codes stop working and the new ones are shown once.
pub async fn twofa_recovery(State(state): State<AppState>, headers: HeaderMap, user: CurrentUser, Form(f): Form<DisableForm>) -> AppResult<Response> {
    let (hash, on): (Option<String>, bool) =
        sqlx::query_as("SELECT password_hash, totp_enabled_at IS NOT NULL FROM users WHERE id = $1").bind(user.id).fetch_one(&state.db).await?;
    if !on {
        return Err(AppError::flash("/account", "Turn on two-factor authentication first."));
    }
    if !security::verify_password(f.password, hash).await {
        return Err(AppError::flash("/account", "Your password is wrong."));
    }
    let codes = security::recovery_codes();
    let mut tx = state.db.begin().await?;
    sqlx::query("DELETE FROM user_recovery_codes WHERE user_id = $1").bind(user.id).execute(&mut *tx).await?;
    for c in &codes {
        sqlx::query("INSERT INTO user_recovery_codes (user_id, code_hash) VALUES ($1, $2)").bind(user.id).bind(security::sha256_hex(c)).execute(&mut *tx).await?;
    }
    audit(&mut *tx, Some(user.id), Some(&user.email), "2FA_RECOVERY_REGENERATED", "user", Some(user.id), None).await?;
    tx.commit().await?;
    page(&state, &headers, Some(&user), "recovery_codes.html", context! { title => "Recovery Codes", subtitle => "Shown only once", codes }).await
}

#[derive(Deserialize)]
pub struct PrefsForm {
    email_notifications: Option<String>,
    language: String,
}

pub async fn account_prefs(State(state): State<AppState>, user: CurrentUser, Form(f): Form<PrefsForm>) -> AppResult<Response> {
    let lang = if f.language == "en" { "en" } else { "id" };
    sqlx::query("UPDATE users SET email_notifications = $2, language = $3 WHERE id = $1").bind(user.id).bind(f.email_notifications.is_some()).bind(lang).execute(&state.db).await?;
    // Bahasa PDF tagihan/penawaran (hanya pelanggan).
    let mut res = redirect_ok("/account", "Preferences saved.");
    res.headers_mut().append(header::SET_COOKIE, header::HeaderValue::from_str(&crate::i18n::lang_cookie(lang)).unwrap());
    Ok(res)
}

/// Quick language switch (works signed in or out).
pub async fn set_language(State(state): State<AppState>, headers: HeaderMap, MaybeUser(user): MaybeUser, Path(lang): Path<String>) -> AppResult<Response> {
    let lang = if lang == "en" { "en" } else { "id" };
    if let Some(u) = &user {
        sqlx::query("UPDATE users SET language = $2 WHERE id = $1").bind(u.id).bind(lang).execute(&state.db).await?;
    }
    let back = headers
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .and_then(|r| r.find("://").and_then(|i| r[i + 3..].find('/').map(|j| r[i + 3 + j..].to_string())))
        .filter(|p| p.starts_with('/') && !p.starts_with("//"))
        .unwrap_or_else(|| "/".into());
    let mut res = redirect(&back);
    res.headers_mut().append(header::SET_COOKIE, header::HeaderValue::from_str(&crate::i18n::lang_cookie(lang)).unwrap());
    Ok(res)
}

#[derive(Deserialize)]
pub struct ProfileForm {
    name: String,
}

/// Staf mengubah namanya sendiri; email dan level tetap diubah Administrator.
pub async fn account_profile(State(state): State<AppState>, user: CurrentUser, Form(f): Form<ProfileForm>) -> AppResult<Response> {
    if !user.is_staff {
        return Err(AppError::NotFound);
    }
    let name = f.name.trim();
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(AppError::flash("/account", "Enter your name (up to 100 characters)."));
    }
    crate::util::check_field("Name", "full_name", name).map_err(|m| AppError::flash("/account", m))?;
    sqlx::query("UPDATE users SET full_name = $2 WHERE id = $1").bind(user.id).bind(name).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "account.name_changed", "user", Some(user.id), None).await?;
    Ok(redirect_ok("/account", "Name saved."))
}

#[derive(Deserialize)]
pub struct PasswordForm {
    current: String,
    password: String,
    confirm: String,
}

pub async fn account_password(State(state): State<AppState>, headers: HeaderMap, user: CurrentUser, Form(f): Form<PasswordForm>) -> AppResult<Response> {
    if let Some(m) = crate::util::password_problem(&f.password) {
        return Err(AppError::flash("/account", m));
    }
    if f.password != f.confirm {
        return Err(AppError::flash("/account", "Passwords do not match."));
    }
    let hash: Option<String> = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1").bind(user.id).fetch_one(&state.db).await?;
    if !security::verify_password(f.current, hash).await {
        return Err(AppError::flash("/account", "Your current password is wrong."));
    }
    let new_hash = security::hash_password(f.password).await?;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1").bind(user.id).bind(new_hash).execute(&state.db).await?;
    // Keep this device signed in, sign out everywhere else.
    let keep = crate::auth::cookie(&headers, crate::auth::SESSION_COOKIE).map(|t| security::sha256_hex(&t)).unwrap_or_default();
    sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND token_hash <> $2").bind(user.id).bind(keep).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "PASSWORD_CHANGED", "user", Some(user.id), None).await?;
    Ok(redirect_ok("/account", "Password changed. Other devices were signed out."))
}

// ───────────── Signature template (staff) ─────────────

/// Upload (or replace) the staff member's signature template: a PNG, kept private, printed only on approved documents.
pub async fn signature_upload(State(state): State<AppState>, user: CurrentUser, mp: axum::extract::Multipart) -> AppResult<Response> {
    let back = "/account#signature";
    if !user.is_staff {
        return Err(AppError::NotFound);
    }
    let f = crate::util::read_multipart(mp, back).await?;
    let Some(file) = f.file("file") else { return Err(AppError::flash(back, "Choose a PNG image.")) };
    if file.bytes.len() > 2 * 1024 * 1024 {
        return Err(AppError::flash(back, "The signature image must be at most 2 MB."));
    }
    crate::signature::decode_png(&file.bytes).map_err(|m| AppError::flash(back, m))?;
    let stored = state.storage.save(user.id, file).await.map_err(|m| AppError::flash(back, m))?;
    if stored.kind.mime() != "image/png" {
        state.storage.remove(&stored.path).await;
        return Err(AppError::flash(back, "Upload a PNG image."));
    }
    let old: Option<String> = sqlx::query_scalar("SELECT signature_path FROM users WHERE id = $1").bind(user.id).fetch_one(&state.db).await?;
    sqlx::query("UPDATE users SET signature_path = $2, signature_updated_at = now() WHERE id = $1").bind(user.id).bind(&stored.path).execute(&state.db).await?;
    if let Some(o) = old {
        state.storage.remove(&o).await;
    }
    audit(&state.db, Some(user.id), Some(&user.email), "account.signature_set", "user", Some(user.id), None).await?;
    Ok(redirect_ok(back, "Signature saved. It is printed only on documents you approve."))
}

pub async fn signature_delete(State(state): State<AppState>, user: CurrentUser) -> AppResult<Response> {
    let back = "/account#signature";
    let old: Option<String> = sqlx::query_scalar("SELECT signature_path FROM users WHERE id = $1").bind(user.id).fetch_one(&state.db).await?;
    sqlx::query("UPDATE users SET signature_path = NULL, signature_updated_at = now() WHERE id = $1").bind(user.id).execute(&state.db).await?;
    if let Some(o) = old {
        state.storage.remove(&o).await;
    }
    audit(&state.db, Some(user.id), Some(&user.email), "account.signature_removed", "user", Some(user.id), None).await?;
    Ok(redirect_ok(back, "Signature removed."))
}

/// Only the owner sees their own signature template.
pub async fn signature_image(State(state): State<AppState>, user: CurrentUser) -> AppResult<Response> {
    let path: Option<String> = sqlx::query_scalar("SELECT signature_path FROM users WHERE id = $1").bind(user.id).fetch_one(&state.db).await?;
    let path = path.ok_or(AppError::NotFound)?;
    serve_file(&state, &path, "image/png", "signature.png", true).await
}
