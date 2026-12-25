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

use super::billing_pdf::{bi, pdf_response, render_form, BillBox, FormDoc, FormTable, Letterhead, Signer, SofBlock};
use super::shared::*;
use crate::auth::{Client, CurrentUser, Staff};
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::i18n;
use crate::render::page;
use crate::state::AppState;
use crate::storage::clean_name;
use crate::util::{audit, len_between, read_multipart, valid_phone, FormData};
use axum::extract::{Multipart, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Form;
use crate::calc::{self, Line};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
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
    pub(crate) fn field(&self, k: &str) -> String {
        self.data.0.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string()
    }
}

pub fn kind_label(kind: &str) -> &'static str {
    match kind {
        "FAB" => "Subscription form (SOF)",
        "BA" => "Order",
        "SPK" => "Work order (SPK)",
        "BAA" => "Activation report (SAC)",
        "BAST" => "Handover report (SHC)",
        "PKS" => "Master service agreement (MSA)",
        "SPKM" => "Internet Partnership work order",
        _ => "Service change agreement",
    }
}

/// The customer sees a BA only once it has been approved for signature.
fn customer_visible(doc: &ServiceDoc) -> bool {
    doc.status != "CANCELLED" && doc.doc_kind != "BA" && (doc.doc_kind == "FAB" || !matches!(doc.status.as_str(), "DRAFT" | "PENDING_APPROVAL"))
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

/// Cara bayar yang boleh dipilih saat menyetujui penawaran. Hanya Wise Managed yang memilih di sini
/// (Network memilih di Formulir Berlangganan): proyek besar lunas / 50 · 30 · 20, barang saja lunas / DP 70% (kurir kami),
/// jasa sekali bayar dan jasa bulanan tanpa pilihan lain.
pub async fn payment_options(state: &AppState, quotation_id: Uuid, line: Option<&str>, dp70_allowed: bool) -> AppResult<Vec<&'static str>> {
    if line != Some("MANAGED") {
        return Ok(vec!["FULL"]);
    }
    if quote_flow(state, quotation_id).await? == "PROJECT" {
        return Ok(vec!["FULL", "STAGED"]);
    }
    let goods_only: bool = sqlx::query_scalar("SELECT COALESCE(bool_and(line_kind::text = 'PERANGKAT'), false) FROM billing_items WHERE document_id = $1").bind(quotation_id).fetch_one(&state.db).await?;
    Ok(if goods_only && dp70_allowed { vec!["FULL", "DP70"] } else { vec!["FULL"] })
}

/// Proyek Wise Managed (pekerjaan jasa di atas nilai ini) memakai SOF, MSA, dan termin 50 · 30 · 20.
pub const PROJECT_MIN_TOTAL: i64 = 50_000_000;

/// "PARTNERSHIP" (Wise Network kemitraan), "PROJECT" (Wise Managed bernilai besar) or "" for the ordinary flow.
pub async fn quote_flow(state: &AppState, quotation_id: Uuid) -> AppResult<&'static str> {
    let row: Option<(Option<String>, i64)> = sqlx::query_as("SELECT service_line::text, total FROM billing_documents WHERE id = $1 AND doc_type = 'QUO'")
        .bind(quotation_id)
        .fetch_optional(&state.db)
        .await?;
    let Some((line, total)) = row else { return Ok("") };
    let items = doc_items(&state.db, quotation_id).await?;
    match line.as_deref() {
        Some("NETWORK") => {
            let names: Vec<&str> = items.iter().map(|i| i.description.as_str()).collect();
            Ok(if super::billing_pdf::is_kso_quote(&state.db, Some("NETWORK"), &names).await? { "PARTNERSHIP" } else { "" })
        }
        Some("MANAGED") => {
            let monthly = items.iter().any(|i| i.line_kind == "MRC");
            let job = items.iter().any(|i| matches!(i.line_kind.as_str(), "JASA" | "OTC"));
            Ok(if !monthly && job && total > PROJECT_MIN_TOTAL { "PROJECT" } else { "" })
        }
        _ => Ok(""),
    }
}

/// Starts the document flow of an accepted quotation of a verified customer, per service line:
/// Wise Network → FAB; Wise Managed → project BA (payment terms); Wise Cloud → order (services awaiting approval).
pub async fn ensure_fab(state: &AppState, quotation_id: Uuid, actor: Option<(Uuid, &str)>) -> AppResult<Option<Uuid>> {
    let line: Option<String> = sqlx::query_scalar(
        "SELECT q.service_line::text FROM billing_documents q JOIN customers c ON c.id = q.customer_id
         WHERE q.id = $1 AND q.doc_type = 'QUO' AND q.accepted_at IS NOT NULL AND q.status <> 'CANCELLED' AND c.status = 'VERIFIED' AND c.archived_at IS NULL",
    )
    .bind(quotation_id)
    .fetch_optional(&state.db)
    .await?
    .flatten();
    let change: Option<Uuid> = sqlx::query_scalar("SELECT change_service_id FROM billing_documents WHERE id = $1").bind(quotation_id).fetch_optional(&state.db).await?.flatten();
    if let (Some(service_id), Some(_)) = (change, line.as_deref()) {
        return change_from_quote(state, quotation_id, service_id, actor).await;
    }
    match line.as_deref() {
        Some("NETWORK") => ensure_line_fab(state, quotation_id, "NETWORK", actor).await,
        Some("MANAGED") => {
            // Wise Managed: jasa berlangganan (baris bulanan) memakai Formulir Berlangganan; barang & jasa sekali bayar tidak.
            let monthly: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM billing_items WHERE document_id = $1 AND line_kind = 'MRC')").bind(quotation_id).fetch_one(&state.db).await?;
            if monthly || quote_flow(state, quotation_id).await? == "PROJECT" {
                ensure_line_fab(state, quotation_id, "MANAGED", actor).await
            } else {
                ensure_project_ba(state, quotation_id, actor).await
            }
        }
        // Wise Cloud (keputusan 21 Des 2026): SPH → Formulir Berlangganan → Berita Acara Aktivasi (tagihan mulai) → MSA.
        Some("CLOUD") => ensure_line_fab(state, quotation_id, "CLOUD", actor).await,
        _ => Ok(None),
    }
}

/// Wise Managed: the project BA records the payment terms of the project value (no FAB).
async fn ensure_project_ba(state: &AppState, quotation_id: Uuid, actor: Option<(Uuid, &str)>) -> AppResult<Option<Uuid>> {
    let row: Option<(Uuid, Option<String>, Option<String>, String)> = sqlx::query_as(
        "SELECT c.id, c.address, c.phone, COALESCE(c.company_name, c.full_name, c.customer_code) FROM billing_documents q JOIN customers c ON c.id = q.customer_id WHERE q.id = $1",
    )
    .bind(quotation_id)
    .fetch_optional(&state.db)
    .await?;
    let Some((customer_id, address, phone, name)) = row else { return Ok(None) };
    // Keputusan 21 Des 2026: cara bayar dipilih saat penawaran disetujui; tanpa Berita Acara proyek yang harus diisi/ditandatangani.
    // Catatan termin tetap disimpan sebagai dokumen internal yang langsung sah, lalu faktur tagihan termin pertama dibuat.
    let (terms, has_job): (Option<String>, bool) = sqlx::query_as(
        "SELECT payment_terms, EXISTS (SELECT 1 FROM billing_items i WHERE i.document_id = q.id AND i.line_kind::text IN ('JASA', 'OTC'))
         FROM billing_documents q WHERE q.id = $1",
    )
    .bind(quotation_id)
    .fetch_one(&state.db)
    .await?;
    let data = serde_json::json!({
        "install_address": address.unwrap_or_default(), "site_pic": "", "site_phone": phone.unwrap_or_default(),
        "install_date": "", "install_time": "", "otc_due_date": "", "otc_terms": terms.unwrap_or_else(|| "FULL".into()), "otc_custom": "", "otc_interval": "30",
        "notes": "", "with_install": if has_job { "1" } else { "0" }, "auto": "1"
    });
    let inserted: Option<(Uuid, String)> = sqlx::query_as(
        "INSERT INTO service_docs (doc_kind, customer_id, quotation_id, service_line, data, created_by, status)
         VALUES ('BA', $1, $2, 'MANAGED', $3, $4, 'SIGNED') ON CONFLICT DO NOTHING RETURNING id, doc_number",
    )
    .bind(customer_id)
    .bind(quotation_id)
    .bind(sqlx::types::Json(data))
    .bind(actor.map(|a| a.0))
    .fetch_optional(&state.db)
    .await?;
    let Some((id, number)) = inserted else { return Ok(None) };
    let number = use_quote_number(state, id, quotation_id).await?.unwrap_or(number);
    audit(&state.db, actor.map(|a| a.0), actor.map(|a| a.1), "doc.created", "service_doc", Some(id), Some(serde_json::json!({ "kind": "ORDER", "number": number, "line": "MANAGED", "auto": true }))).await?;
    let ba = load(state, id).await?;
    create_otc_invoices_by(state, &ba, "BA", actor).await?;
    // Barang saja (tanpa jasa): setelah dikirim dicatat dalam Berita Acara Serah Terima.
    if !has_job {
        let extra = serde_json::json!({ "handover_date": "", "trial_notes": "", "serial_numbers": "" });
        create_child(state, "BAST", Some(&ba), ba.customer_id, ba.quotation_id, "MANAGED", extra, actor).await?;
    }
    let _ = name;
    Ok(Some(id))
}

/// The internal order record (not a document anybody signs) carries the quotation number.
async fn use_quote_number(state: &AppState, doc_id: Uuid, quotation_id: Uuid) -> AppResult<Option<String>> {
    Ok(sqlx::query_scalar("UPDATE service_docs s SET doc_number = q.doc_number FROM billing_documents q WHERE s.id = $1 AND q.id = $2 AND q.doc_number IS NOT NULL RETURNING s.doc_number")
        .bind(doc_id)
        .bind(quotation_id)
        .fetch_optional(&state.db)
        .await?)
}

/// Wise Cloud: an accepted quotation becomes an order — one service per monthly line, awaiting approval (activation)
/// by the Direktur, CTO or Manager. One-time lines ride on the first invoice as the setup fee.
#[allow(dead_code)]
async fn ensure_cloud_order(state: &AppState, quotation_id: Uuid, actor: Option<(Uuid, &str)>) -> AppResult<usize> {
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM user_services WHERE quotation_id = $1)").bind(quotation_id).fetch_one(&state.db).await?;
    if exists {
        return Ok(0);
    }
    let (customer_id, quote_no): (Uuid, String) = sqlx::query_as("SELECT customer_id, COALESCE(doc_number, '') FROM billing_documents WHERE id = $1").bind(quotation_id).fetch_one(&state.db).await?;
    let n = create_services(state, customer_id, quotation_id, "CLOUD", false).await?;
    if n > 0 {
        audit(&state.db, actor.map(|a| a.0), actor.map(|a| a.1), "order.created", "billing_document", Some(quotation_id), Some(serde_json::json!({ "services": n, "quotation": quote_no }))).await?;
        notify_roles(state, &["direktur", "cto", "manager"], "Cloud order awaiting approval", &quote_no, "/backend/services?status=PENDING_ACTIVATION").await?;
    }
    Ok(n)
}

/// One service per monthly (MRC) line of the quotation. `active`: Network/Managed services go live at the BAA,
/// billing starts at the BAST (next_invoice_date stays empty until then). Cloud services wait for approval and
/// carry the one-time lines as their setup fee.
async fn create_services(state: &AppState, customer_id: Uuid, quotation_id: Uuid, line: &str, active: bool) -> AppResult<usize> {
    let items = doc_items(&state.db, quotation_id).await?;
    let setup: i64 = if active { 0 } else { items.iter().filter(|i| i.line_kind != "MRC").map(|i| i.amount).sum() };
    let mut n = 0;
    for (k, it) in items.iter().filter(|i| i.line_kind == "MRC").enumerate() {
        sqlx::query(
            "INSERT INTO user_services (customer_id, service_name, status, billing_cycle, unit_price, setup_fee, setup_billed, service_line, quotation_id, activated_at)
             VALUES ($1, $2, $3::service_status, 'MONTHLY', $4, $5, $6, $7::service_line, $8, CASE WHEN $9 THEN now() END)",
        )
        .bind(customer_id)
        .bind(&it.description)
        .bind(if active { "ACTIVE" } else { "PENDING_ACTIVATION" })
        .bind(it.amount)
        .bind(if k == 0 { setup } else { 0 })
        .bind(active || setup == 0 || k > 0)
        .bind(line)
        .bind(quotation_id)
        .bind(active)
        .execute(&state.db)
        .await?;
        n += 1;
    }
    Ok(n)
}

/// Called after a Cloud service of a quotation is activated (order approved): drafts the PKS once.
pub async fn on_service_activated(state: &AppState, service_id: Uuid, actor: (Uuid, &str)) -> AppResult<()> {
    let row: Option<(Option<Uuid>, String, Uuid)> =
        sqlx::query_as("SELECT quotation_id, service_line::text, customer_id FROM user_services WHERE id = $1").bind(service_id).fetch_optional(&state.db).await?;
    if let Some((Some(q), line, customer_id)) = row {
        if line == "CLOUD" {
            ensure_pks(state, customer_id, Some(q), None, "CLOUD", Some(actor)).await?;
        }
    }
    Ok(())
}

/// Creates the FAB draft for an accepted Wise Network quotation of a verified customer (once per quotation).
async fn ensure_line_fab(state: &AppState, quotation_id: Uuid, line: &str, actor: Option<(Uuid, &str)>) -> AppResult<Option<Uuid>> {
    let row: Option<(Uuid, Option<String>, Uuid, String)> = sqlx::query_as(
        "SELECT c.id, c.address, c.user_id, COALESCE(q.doc_number, '') FROM billing_documents q JOIN customers c ON c.id = q.customer_id
         WHERE q.id = $1 AND q.doc_type = 'QUO' AND q.service_line::text = $2 AND q.accepted_at IS NOT NULL AND q.status <> 'CANCELLED'
           AND c.status = 'VERIFIED' AND c.archived_at IS NULL
           AND NOT EXISTS (SELECT 1 FROM service_docs s WHERE s.quotation_id = q.id AND s.doc_kind = 'FAB' AND s.status <> 'CANCELLED')",
    )
    .bind(quotation_id)
    .bind(line)
    .fetch_optional(&state.db)
    .await?;
    let Some((customer_id, address, user_id, quote_no)) = row else { return Ok(None) };
    let flow = quote_flow(state, quotation_id).await?;
    let terms: Option<String> = sqlx::query_scalar("SELECT payment_terms FROM billing_documents WHERE id = $1").bind(quotation_id).fetch_one(&state.db).await?;
    let data = serde_json::json!({ "install_address": address.unwrap_or_default(), "site_pic": "", "site_phone": "", "flow": flow, "otc_terms": terms.unwrap_or_else(|| "FULL".into()) });
    let inserted: Option<(Uuid, String)> = sqlx::query_as(
        "INSERT INTO service_docs (doc_kind, customer_id, quotation_id, service_line, data, created_by)
         VALUES ('FAB', $1, $2, $5::service_line, $3, $4) ON CONFLICT DO NOTHING RETURNING id, doc_number",
    )
    .bind(customer_id)
    .bind(quotation_id)
    .bind(sqlx::types::Json(data))
    .bind(actor.map(|a| a.0))
    .bind(line)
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
        "SELECT id FROM billing_documents WHERE customer_id = $1 AND doc_type = 'QUO' AND accepted_at IS NOT NULL AND status <> 'CANCELLED'",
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
    device_list: String,
    #[serde(default)]
    site_coords: String,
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
    with_install: String,
    activation_date: String,
    service_detail: String,
    device_sn: String,
    device_ip: String,
    bandwidth: String,
    public_ip: String,
    vlan: String,
    test_optic: String,
    test_down: String,
    test_up: String,
    test_latency: String,
    test_loss: String,
    handover_date: String,
    trial_notes: String,
    serial_numbers: String,
    contract_months: String,
    start_date: String,
    #[serde(default)]
    partner_area: String,
    #[serde(default)]
    partner_share: String,
    new_name: String,
    new_price: String,
    effective_date: String,
    otc_amount: String,
    otc_desc: String,
    submit: Option<String>,
    /// Isian SAC/SHC lain (titik A/B, rack, standar & status tes); disaring `cert_docs::EXTRA_KEYS`.
    #[serde(flatten)]
    extra: std::collections::HashMap<String, String>,
    // Formulir Berlangganan: kelengkapan teknis & titik terminasi (pelanggan) dan "Dari Kami" (staf).
    tech_ip_mode: String,
    tech_jumbo: String,
    tech_mtu: String,
    tech_ipv6: String,
    tech_rdns: String,
    bgp_asn: String,
    bgp_asset: String,
    bgp_prefix: String,
    bgp_down_asn: String,
    bgp_down_prefix: String,
    site_name: String,
    site_building: String,
    site_device: String,
    site_backup: String,
    site_bm: String,
    site_hours: String,
    site_rules: String,
    tech_type: String,
    tech_routing: String,
    tech_capacity: String,
    tech_media: String,
    tech_p2p: String,
    tech_public: String,
    tech_vlan: String,
    tech_port: String,
    tech_iface: String,
    #[serde(default)]
    sla: String,
    term_pop: String,
    term_path: String,
    term_ix: String,
    term_port: String,
    #[serde(default)]
    bhp_pct: String,
    #[serde(default)]
    uso_pct: String,
}

/// Varian Formulir Berlangganan (kanvas): CLOUD, MANAGED, NETWORK (umum) atau TRANSIT.
pub async fn fab_variant(state: &AppState, line: Option<&str>, items: &[BillingItem]) -> AppResult<&'static str> {
    Ok(match line {
        Some("CLOUD") => "CLOUD",
        Some("MANAGED") => "MANAGED",
        _ => {
            let names: Vec<&str> = items.iter().map(|i| i.description.as_str()).collect();
            if super::billing_pdf::sk_key_for(&state.db, Some("NETWORK"), &names).await? == "TRANSIT" { "TRANSIT" } else { "NETWORK" }
        }
    })
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// OTC instalments in percent: lunas (100), 2× 50/50, or a custom list such as "30,70" (2–6 parts, summing to 100).
pub fn otc_percents(terms: &str, custom: &str) -> Result<Vec<i64>, &'static str> {
    match terms {
        "FULL" | "" => Ok(vec![100]),
        "HALF" => Ok(vec![50, 50]),
        "STAGED" => Ok(vec![50, 30, 20]),
        "DP70" => Ok(vec![70, 30]),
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

/// The instalments with the milestone that issues each invoice: "BA" (the signed form or order), "SPK" (work order
/// issued), "BAA" or "BAST". 50 · 30 · 20: Managed projects 30% at the work order and 20% after SHC; Partnership 30% at
/// the internal work order and 20% after SAC (no handover). Orders made before 24 Des keep 30% after SAC, 20% after SHC.
/// DP 70% → 30% after SHC (goods: on delivery).
pub fn termin_plan(terms: &str, custom: &str, flow: &str) -> Vec<(i64, &'static str)> {
    let pcts = otc_percents(terms, custom).unwrap_or_else(|_| vec![100]);
    match terms {
        "STAGED" if flow == "PROJECT" => vec![(50, "BA"), (30, "SPK"), (20, "BAST")],
        "STAGED" if flow == "PARTNERSHIP" => vec![(50, "BA"), (30, "SPK"), (20, "BAA")],
        "STAGED" => vec![(50, "BA"), (30, "BAA"), (20, "BAST")],
        "DP70" => vec![(70, "BA"), (30, "BAST")],
        _ => pcts.into_iter().map(|p| (p, "BA")).collect(),
    }
}

/// Splits `amount` by percentages; the last part takes the rounding remainder.
fn split_amount(amount: i64, pcts: &[i64]) -> Vec<i64> {
    let mut out = Vec::with_capacity(pcts.len());
    let mut used = 0;
    for (i, p) in pcts.iter().enumerate() {
        let part = if i + 1 == pcts.len() { amount - used } else { (amount * p + 50) / 100 };
        used += part;
        out.push(part);
    }
    out
}

async fn save_doc(state: &AppState, doc: &ServiceDoc, f: &DocForm, actor: &CurrentUser, back: &str) -> AppResult<bool> {
    match doc.doc_kind.as_str() {
        "FAB" => save_fab(state, doc, f, actor, back).await,
        "BAA" | "BAST" | "PKS" | "SPKM" if actor.is_staff => save_followup_doc(state, doc, f, actor, back).await,
        _ => Err(AppError::flash(back, "This form can no longer be changed.")),
    }
}

/// Drafts the invoices of the instalments that `milestone` releases ("BA", "BAA" or "BAST"): every non-monthly line of
/// the quotation (OTC for Network, project value for Managed), split by the agreed termin. They wait for approval in
/// Billing like any other invoice. Each instalment is invoiced once.
async fn create_otc_invoices(state: &AppState, ba: &ServiceDoc, milestone: &str, actor: &CurrentUser) -> AppResult<usize> {
    create_otc_invoices_by(state, ba, milestone, Some((actor.id, actor.email.as_str()))).await
}

async fn create_otc_invoices_by(state: &AppState, ba: &ServiceDoc, milestone: &str, actor: Option<(Uuid, &str)>) -> AppResult<usize> {
    let items: Vec<BillingItem> = if ba.field("change") == "1" {
        // BA ke-2: the one-time fee written on the BA (from the quotation's one-time lines, or typed by staff).
        let amount: i64 = ba.field("otc_amount").parse().unwrap_or(0);
        let desc = ba.field("otc_desc");
        let desc = if desc.is_empty() { format!("Biaya perubahan layanan {}", ba.field("service_code")) } else { desc };
        if amount > 0 { vec![BillingItem { description: desc, quantity: Decimal::ONE, unit_price: amount, amount, line_kind: "OTC".into() }] } else { Vec::new() }
    } else {
        let Some(quote) = ba.quotation_id else { return Ok(0) };
        doc_items(&state.db, quote).await?.into_iter().filter(|i| i.line_kind != "MRC" && i.amount > 0).collect()
    };
    if items.is_empty() {
        return Ok(0);
    }
    let plan = termin_plan(&ba.field("otc_terms"), &ba.field("otc_custom"), &ba.field("flow"));
    let pcts: Vec<i64> = plan.iter().map(|(p, _)| *p).collect();
    let portions: Vec<Vec<i64>> = items.iter().map(|it| split_amount(it.amount, &pcts)).collect();
    let today = super::staff::local_today(state);
    let company = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
    let due_days = company.due_days(ba.service_line.as_deref());
    let first_due = NaiveDate::parse_from_str(&ba.field("otc_due_date"), "%Y-%m-%d").unwrap_or(today + Duration::days(due_days));
    let interval: i64 = ba.field("otc_interval").parse().ok().filter(|n| (1..=180).contains(n)).unwrap_or(30);
    let ent = ba.customer_type == "ENT";
    let number = ba.doc_number.clone().unwrap_or_default();
    let label = if ba.service_line.as_deref() == Some("MANAGED") { "Project" } else { "OTC" };
    let mut tx = state.db.begin().await?;
    // Serialise per BA so a double submit cannot draft an instalment twice.
    sqlx::query("SELECT id FROM service_docs WHERE id = $1 FOR UPDATE").bind(ba.id).execute(&mut *tx).await?;
    let n = plan.len();
    let mut created = Vec::new();
    let mut ba_index = 0_i64;
    for (ti, (pct, when)) in plan.iter().enumerate() {
        let when: &str = when;
        let dated = when == "BA";
        let due = if dated { first_due + Duration::days(interval * ba_index) } else { today + Duration::days(due_days) };
        if dated {
            ba_index += 1;
        }
        if when != milestone {
            continue;
        }
        let termin = (ti + 1) as i16;
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM billing_documents WHERE source_doc_id = $1 AND source_termin = $2)").bind(ba.id).bind(termin).fetch_one(&mut *tx).await?;
        if exists {
            continue;
        }
        let mut lines: Vec<(Line, &str)> = Vec::new();
        for (k, it) in items.iter().enumerate() {
            let portion = portions[k][ti];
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
        let issue = today.min(due);
        let note = if n > 1 { format!("{label} {number} — termin {}/{} ({pct}%).", ti + 1, n) } else { format!("{label} {number}.") };
        let (doc_id, doc_number): (Uuid, String) = sqlx::query_as(
            "INSERT INTO billing_documents (doc_type, customer_id, issue_date, due_date, notes, created_by, subtotal, dpp, vat, stamp_duty, total, service_line, source_doc_id, source_termin)
             VALUES ('INV', $1, $2, $3, $4, $5, $6, $7, $8, 0, $9, $10::service_line, $11, $12) RETURNING id, doc_number",
        )
        .bind(ba.customer_id)
        .bind(issue)
        .bind(due)
        .bind(&note)
        .bind(actor.map(|a| a.0))
        .bind(t.subtotal)
        .bind(t.dpp)
        .bind(t.vat)
        .bind(t.total)
        .bind(ba.service_line.as_deref())
        .bind(ba.id)
        .bind(termin)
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
        audit(&mut *tx, actor.map(|a| a.0), actor.map(|a| a.1), "billing.otc_from_ba", "billing_document", Some(doc_id), Some(serde_json::json!({ "doc_number": doc_number, "ba": number, "termin": ti + 1, "of": n, "milestone": milestone, "total": t.total })))
            .await?;
        created.push(doc_number);
    }
    if !created.is_empty() {
        sqlx::query(
            "INSERT INTO notifications (user_id, title, body, link)
             SELECT DISTINCT user_id, 'OTC invoice awaiting approval', $1, '/backend/billing?tab=pending' FROM user_roles
             WHERE role IN ('direktur', 'cto', 'admin') AND account_enabled(user_id)",
        )
        .bind(format!("{} · {number}", created.join(", ")))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(created.len())
}

/// Whether the work order may start: the first instalment (DP or full OTC) is paid, or nothing is invoiced.
pub async fn first_instalment_paid(state: &AppState, ba_id: Uuid) -> AppResult<bool> {
    let st: Option<String> = sqlx::query_scalar("SELECT status::text FROM billing_documents WHERE source_doc_id = $1 AND status <> 'CANCELLED' ORDER BY source_termin NULLS LAST, created_at LIMIT 1")
        .bind(ba_id)
        .fetch_optional(&state.db)
        .await?;
    Ok(st.is_none_or(|s| s == "PAID"))
}

/// The instalment due when the work order is issued (second part of 50 · 30 · 20).
pub async fn on_work_order_issued(state: &AppState, ba_id: Uuid, actor: (Uuid, &str)) -> AppResult<()> {
    let ba = load(state, ba_id).await?;
    create_otc_invoices_by(state, &ba, "SPK", Some(actor)).await?;
    Ok(())
}

/// Proyek: SPK terbit setelah MSA ditandatangani.
pub async fn project_msa_missing(state: &AppState, ba_id: Uuid) -> AppResult<bool> {
    let ba = load(state, ba_id).await?;
    if ba.field("flow") != "PROJECT" {
        return Ok(false);
    }
    let signed: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM service_docs WHERE parent_id = $1 AND doc_kind = 'PKS' AND status = 'SIGNED')").bind(ba_id).fetch_one(&state.db).await?;
    Ok(!signed)
}

/// A follow-up document (BAA, BAST, PKS) of a root BA, or of a Cloud quotation for the PKS. Site data is copied in.
#[allow(clippy::too_many_arguments)]
async fn create_child(state: &AppState, kind: &str, root: Option<&ServiceDoc>, customer_id: Uuid, quotation_id: Option<Uuid>, line: &str, extra: serde_json::Value, actor: Option<(Uuid, &str)>) -> AppResult<Option<Uuid>> {
    let mut data = serde_json::json!({ "install_address": "", "site_pic": "", "site_phone": "", "notes": "" });
    if let (Some(r), Some(o)) = (root, data.as_object_mut()) {
        for k in ["install_address", "site_pic", "site_phone", "site_coords"] {
            o.insert(k.into(), serde_json::Value::String(r.field(k)));
        }
    }
    if let (Some(o), Some(e)) = (data.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            o.insert(k.clone(), v.clone());
        }
    }
    let inserted: Option<(Uuid, String)> = sqlx::query_as(
        "INSERT INTO service_docs (doc_kind, customer_id, quotation_id, service_line, data, created_by, parent_id)
         VALUES ($1, $2, $3, $4::service_line, $5, $6, $7) ON CONFLICT DO NOTHING RETURNING id, doc_number",
    )
    .bind(kind)
    .bind(customer_id)
    .bind(quotation_id)
    .bind(line)
    .bind(sqlx::types::Json(data))
    .bind(actor.map(|a| a.0))
    .bind(root.map(|r| r.id))
    .fetch_optional(&state.db)
    .await?;
    let Some((id, number)) = inserted else { return Ok(None) };
    audit(&state.db, actor.map(|a| a.0), actor.map(|a| a.1), "doc.created", "service_doc", Some(id), Some(serde_json::json!({ "kind": kind, "number": number }))).await?;
    let (title, roles): (&str, &[&str]) = match kind {
        "BAA" => ("Activation report to complete", &["direktur", "cto", "manager"]),
        "BAST" => ("Handover report to complete", &["direktur", "cto", "manager"]),
        "SPKM" => ("Internet Partnership work order to complete", &["direktur", "cto", "admin"]),
        _ => ("Master service agreement to complete", &["direktur", "cto", "admin"]),
    };
    notify_roles(state, roles, title, &number, &format!("/backend/docs/{id}")).await?;
    Ok(Some(id))
}

/// BAA after the (first) work order of a BA is done; device data comes from the work order.
pub async fn ensure_baa(state: &AppState, ba_id: Uuid, device_sn: Option<String>, device_ip: Option<String>, actor: (Uuid, &str)) -> AppResult<Option<Uuid>> {
    let ba = load(state, ba_id).await?;
    if !matches!(ba.doc_kind.as_str(), "BA" | "FAB") || ba.status != "SIGNED" {
        return Ok(None);
    }
    let line = ba.service_line.clone().unwrap_or_else(|| "NETWORK".into());
    // Wise Managed: setelah SPK selesai langsung Berita Acara Serah Terima (tanpa Berita Acara Aktivasi);
    // termin "SPK selesai" (30% pada 50-30-20) ditagih sekarang.
    if line == "MANAGED" {
        create_otc_invoices_by(state, &ba, "BAA", Some(actor)).await?;
        return ensure_bast(state, &ba, actor).await;
    }
    let today = super::staff::local_today(state).format("%Y-%m-%d").to_string();
    let extra = serde_json::json!({
        "activation_date": today, "service_detail": "", "device_sn": device_sn.unwrap_or_default(), "device_ip": device_ip.unwrap_or_default(),
        "trial_days": if line == "NETWORK" && ba.field("flow") != "PARTNERSHIP" { "7" } else { "0" }
    });
    create_child(state, "BAA", Some(&ba), ba.customer_id, ba.quotation_id, &line, extra, Some(actor)).await
}

async fn ensure_bast(state: &AppState, ba: &ServiceDoc, actor: (Uuid, &str)) -> AppResult<Option<Uuid>> {
    let line = ba.service_line.clone().unwrap_or_else(|| "NETWORK".into());
    let extra = serde_json::json!({ "handover_date": "", "trial_notes": "", "serial_numbers": "" });
    create_child(state, "BAST", Some(ba), ba.customer_id, ba.quotation_id, &line, extra, Some(actor)).await
}

/// Masa kontrak (bulan) yang diisi di SOF penawaran ini; bawaan 12 sesuai S&K.
async fn contract_months(state: &AppState, quotation_id: Option<Uuid>) -> AppResult<String> {
    let v: Option<String> = sqlx::query_scalar("SELECT data->>'contract_months' FROM service_docs WHERE quotation_id = $1 AND doc_kind = 'FAB' AND COALESCE(data->>'contract_months', '') <> '' ORDER BY created_at DESC LIMIT 1")
        .bind(quotation_id)
        .fetch_optional(&state.db)
        .await?
        .flatten();
    Ok(v.unwrap_or_else(|| "12".into()))
}

async fn ensure_pks(state: &AppState, customer_id: Uuid, quotation_id: Option<Uuid>, root: Option<&ServiceDoc>, line: &str, actor: Option<(Uuid, &str)>) -> AppResult<Option<Uuid>> {
    let today = super::staff::local_today(state).format("%Y-%m-%d").to_string();
    let extra = serde_json::json!({ "contract_months": contract_months(state, quotation_id).await?, "start_date": today });
    create_child(state, "PKS", root, customer_id, quotation_id, line, extra, actor).await
}

/// BAA, BAST and PKS details, filled in by staff. With `submit` they go to the approver of that document.
async fn save_followup_doc(state: &AppState, doc: &ServiceDoc, f: &DocForm, actor: &CurrentUser, back: &str) -> AppResult<bool> {
    if doc.status != "DRAFT" {
        return Err(AppError::flash(back, "This form can no longer be changed."));
    }
    let allowed = match doc.doc_kind.as_str() {
        "PKS" | "SPKM" => actor.caps.legal || actor.caps.approve,
        _ => actor.caps.noc || actor.caps.approve,
    };
    if !allowed {
        return Err(AppError::flash(back, "You cannot fill in this document."));
    }
    let submit = f.submit.is_some();
    let clip = |s: &str, n: usize| s.trim().chars().take(n).collect::<String>();
    let date_ok = |d: &str| d.is_empty() || NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok();
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut base: Vec<(&str, String)> = vec![("notes", clip(&f.notes, 1000))];
    match doc.doc_kind.as_str() {
        "BAA" => {
            let d = f.activation_date.trim().to_string();
            if !date_ok(&d) {
                return Err(AppError::flash(back, "Check the dates and the time."));
            }
            if submit && d.is_empty() {
                return Err(AppError::flash(back, "Fill in the activation date."));
            }
            base.extend([("activation_date", d), ("service_detail", clip(&f.service_detail, 1000)), ("device_sn", clip(&f.device_sn, 200)), ("device_ip", clip(&f.device_ip, 200))]);
            // Spesifikasi & hasil tes aktivasi (kanvas SAC); kosong = tidak dicetak.
            for (k, v) in [("bandwidth", &f.bandwidth), ("public_ip", &f.public_ip), ("vlan", &f.vlan), ("test_optic", &f.test_optic), ("test_down", &f.test_down), ("test_up", &f.test_up), ("test_latency", &f.test_latency), ("test_loss", &f.test_loss)] {
                base.push((k, clip(v, 80)));
            }
            for k in super::cert_docs::extra_keys() {
                if let Some(v) = f.extra.get(&k) {
                    fields.push((k, clip(v, 500)));
                }
            }
        }
        "BAST" => {
            for k in super::cert_docs::SHC_KEYS {
                if let Some(v) = f.extra.get(k) {
                    fields.push((k.to_string(), clip(v, 500)));
                }
            }
            let d = f.handover_date.trim().to_string();
            if !date_ok(&d) {
                return Err(AppError::flash(back, "Check the dates and the time."));
            }
            if submit && d.is_empty() {
                return Err(AppError::flash(back, "Fill in the handover date."));
            }
            if submit {
                // Wise Network: the 7-day trial must be over (approvers may close it early; audited).
                let trial_until: Option<NaiveDate> = sqlx::query_scalar(
                    "SELECT (data->>'trial_until')::date FROM service_docs WHERE parent_id = $1 AND doc_kind = 'BAA' AND status = 'SIGNED' AND data->>'trial_until' <> '' LIMIT 1",
                )
                .bind(doc.parent_id)
                .fetch_optional(&state.db)
                .await?
                .flatten();
                if let Some(until) = trial_until {
                    if super::staff::local_today(state) < until {
                        if !actor.caps.approve {
                            return Err(AppError::flash(back, format!("{} {}.", i18n::tr_in(&actor.language, "The trial runs until"), until.format("%d/%m/%Y"))));
                        }
                        audit(&state.db, Some(actor.id), Some(&actor.email), "doc.trial_closed_early", "service_doc", Some(doc.id), Some(serde_json::json!({ "trial_until": until }))).await?;
                    }
                }
            }
            base.extend([("handover_date", d), ("trial_notes", clip(&f.trial_notes, 2000)), ("serial_numbers", clip(&f.serial_numbers, 2000))]);
            for k in ["trial_issue", "trial_uptime"] {
                if let Some(v) = f.extra.get(k) {
                    fields.push((k.to_string(), clip(v, 200)));
                }
            }
        }
        _ => {
            let months: i64 = f.contract_months.trim().parse().unwrap_or(0);
            let d = f.start_date.trim().to_string();
            if !date_ok(&d) || (!f.contract_months.trim().is_empty() && !(1..=120).contains(&months)) {
                return Err(AppError::flash(back, "Contract length must be 1–120 months and the start date valid."));
            }
            if submit && (d.is_empty() || months == 0) {
                return Err(AppError::flash(back, "Fill in the contract length and the start date."));
            }
            base.extend([("contract_months", if months > 0 { months.to_string() } else { String::new() }), ("start_date", d)]);
            if doc.doc_kind == "SPKM" {
                let (area, share) = (clip(&f.partner_area, 200), clip(&f.partner_share, 500));
                if submit && (area.is_empty() || share.is_empty()) {
                    return Err(AppError::flash(back, "Fill in the partnership area and the partner fee."));
                }
                base.extend([("partner_area", area), ("partner_share", share)]);
            }
        }
    }
    fields.extend(base.into_iter().map(|(k, v)| (k.to_string(), v)));
    let mut data = doc.data.0.clone();
    if let Some(o) = data.as_object_mut() {
        for (k, v) in fields {
            o.insert(k, serde_json::Value::String(v));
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
        let roles: &[&str] = match doc.doc_kind.as_str() {
            "PKS" | "SPKM" => &["direktur"],
            "BAA" => &["direktur", "cto", "manager"],
            _ => &["direktur", "cto"],
        };
        notify_roles(state, roles, "Document awaiting approval", &format!("{number} · {}", doc.customer_name), &format!("/backend/docs/{}", doc.id)).await?;
    }
    Ok(submit)
}

// ───────────── BA ke-2: service change (upgrade / downgrade) ─────────────

/// First day of the month after `d`.
fn first_of_next_month(d: NaiveDate) -> NaiveDate {
    let (y, m) = if d.month() == 12 { (d.year() + 1, 1) } else { (d.year(), d.month() + 1) };
    NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(d)
}

/// Earliest effective date: an upgrade may start today, a downgrade on the 1st of next month.
pub fn earliest_effective(today: NaiveDate, upgrade: bool) -> NaiveDate {
    if upgrade { today } else { first_of_next_month(today) }
}

/// An accepted quotation marked as a change applies to the service without any further document: the first monthly
/// line is the new service (an upgrade from today, a downgrade from the 1st of next month), other lines are invoiced
/// as one-time fees.
async fn change_from_quote(state: &AppState, quotation_id: Uuid, service_id: Uuid, actor: Option<(Uuid, &str)>) -> AppResult<Option<Uuid>> {
    let items = doc_items(&state.db, quotation_id).await?;
    let Some(mrc) = items.iter().find(|i| i.line_kind == "MRC") else { return Ok(None) };
    let otc: i64 = items.iter().filter(|i| i.line_kind != "MRC").map(|i| i.amount).sum();
    let otc_desc = items.iter().filter(|i| i.line_kind != "MRC").map(|i| i.description.clone()).collect::<Vec<_>>().join(", ");
    let svc: Option<(Uuid, String, String, i64, String)> = sqlx::query_as(
        "SELECT customer_id, service_code, service_name, unit_price, service_line::text FROM user_services WHERE id = $1 AND status = 'ACTIVE'",
    )
    .bind(service_id)
    .fetch_optional(&state.db)
    .await?;
    let Some((customer_id, code, old_name, old_price, line)) = svc else { return Ok(None) };
    let effective = earliest_effective(super::staff::local_today(state), mrc.amount >= old_price);
    let data = serde_json::json!({
        "auto": "1", "change": "1", "service_id": service_id, "service_code": code, "old_name": old_name, "old_price": old_price.to_string(),
        "new_name": mrc.description, "new_price": mrc.amount.to_string(), "effective_date": effective.format("%Y-%m-%d").to_string(),
        "otc_amount": otc.to_string(), "otc_desc": otc_desc, "otc_terms": "FULL", "otc_custom": "", "otc_interval": "30", "otc_due_date": "", "notes": ""
    });
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO service_docs (doc_kind, customer_id, quotation_id, service_line, data, created_by, status)
         SELECT 'BA', $1, $2, $3::service_line, $4, $5, 'SIGNED'
         WHERE NOT EXISTS (SELECT 1 FROM service_docs WHERE quotation_id = $2 AND doc_kind = 'BA' AND status <> 'CANCELLED')
         ON CONFLICT DO NOTHING RETURNING id",
    )
    .bind(customer_id)
    .bind(quotation_id)
    .bind(&line)
    .bind(sqlx::types::Json(data))
    .bind(actor.map(|a| a.0))
    .fetch_optional(&state.db)
    .await?;
    let Some(id) = inserted else { return Ok(None) };
    use_quote_number(state, id, quotation_id).await?;
    audit(&state.db, actor.map(|a| a.0), actor.map(|a| a.1), "service.change", "service_doc", Some(id), Some(serde_json::json!({ "service": code, "effective": effective.to_string() }))).await?;
    let doc = load(state, id).await?;
    create_otc_invoices_by(state, &doc, "BA", actor).await?;
    apply_or_schedule_change(state, &doc, actor).await?;
    Ok(Some(id))
}

/// Change value (new monthly price + one-time fee) from which only the Direktur approves.
pub const CHANGE_DIREKTUR_FROM: i64 = 10_000_000;

/// Applies a signed change to its service: now when the effective date has come, otherwise it waits on the service.
async fn apply_or_schedule_change(state: &AppState, doc: &ServiceDoc, actor: Option<(Uuid, &str)>) -> AppResult<()> {
    let Ok(service_id) = Uuid::parse_str(&doc.field("service_id")) else { return Ok(()) };
    let price: i64 = doc.field("new_price").parse().unwrap_or(0);
    let effective = NaiveDate::parse_from_str(&doc.field("effective_date"), "%Y-%m-%d").unwrap_or_else(|_| super::staff::local_today(state));
    sqlx::query("UPDATE user_services SET pending_name = $2, pending_price = $3, pending_from = $4, pending_doc_id = $5 WHERE id = $1")
        .bind(service_id)
        .bind(doc.field("new_name"))
        .bind(price)
        .bind(effective)
        .bind(doc.id)
        .execute(&state.db)
        .await?;
    apply_pending_changes(state, actor).await?;
    Ok(())
}

/// Applies pending service changes whose effective date has come (or that start exactly on the next billing period).
/// An upgrade in a period that is already invoiced gets a pro-rata invoice for the difference; a downgrade only
/// lowers the next invoices.
pub async fn apply_pending_changes(state: &AppState, actor: Option<(Uuid, &str)>) -> AppResult<u32> {
    apply_changes(state, actor, false).await
}

/// Before recurring billing: also changes that start exactly with the period about to be invoiced.
pub async fn apply_changes_before_billing(state: &AppState) -> AppResult<u32> {
    apply_changes(state, None, true).await
}

async fn apply_changes(state: &AppState, actor: Option<(Uuid, &str)>, with_next_period: bool) -> AppResult<u32> {
    let today = super::staff::local_today(state);
    #[derive(sqlx::FromRow)]
    struct Pending {
        id: Uuid,
        customer_id: Uuid,
        service_name: String,
        unit_price: i64,
        pending_name: String,
        pending_price: i64,
        pending_from: NaiveDate,
        next_invoice_date: Option<NaiveDate>,
        service_line: String,
        customer_type: String,
        pending_doc_id: Option<Uuid>,
    }
    let rows: Vec<Pending> = sqlx::query_as(
        "SELECT s.id, s.customer_id, s.service_name, s.unit_price, s.pending_name, s.pending_price, s.pending_from, s.next_invoice_date,
                s.service_line::text AS service_line, c.customer_type::text AS customer_type, s.pending_doc_id
         FROM user_services s JOIN customers c ON c.id = s.customer_id
         WHERE s.pending_from IS NOT NULL AND s.pending_name IS NOT NULL AND s.pending_price IS NOT NULL
           AND (s.pending_from <= $1 OR ($2 AND s.pending_from = s.next_invoice_date))",
    )
    .bind(today)
    .bind(with_next_period)
    .fetch_all(&state.db)
    .await?;
    let mut n = 0;
    for p in rows {
        let mut tx = state.db.begin().await?;
        let res = sqlx::query(
            "UPDATE user_services SET service_name = $2, unit_price = $3, pending_name = NULL, pending_price = NULL, pending_from = NULL, pending_doc_id = NULL
             WHERE id = $1 AND pending_from = $4",
        )
        .bind(p.id)
        .bind(&p.pending_name)
        .bind(p.pending_price)
        .bind(p.pending_from)
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() != 1 {
            continue;
        }
        let diff = p.pending_price - p.unit_price;
        let mut invoice = None;
        if let (true, Some(next)) = (diff > 0, p.next_invoice_date) {
            if next > p.pending_from {
                // Upgrade inside an invoiced period: the rest of that month pro-rata, plus whole months up to `next`.
                let mut amount = if p.pending_from.day() == 1 { diff } else { calc::pro_rata(diff, p.pending_from) };
                let mut m = first_of_next_month(p.pending_from);
                while m < next {
                    amount += diff;
                    m = first_of_next_month(m);
                }
                let desc = format!("Upgrade {} → {} — selisih {} s/d {}", p.service_name, p.pending_name, p.pending_from.format("%d/%m/%Y"), next.pred_opt().unwrap_or(next).format("%d/%m/%Y"));
                let lines = vec![Line { description: desc.clone(), quantity: Decimal::ONE, unit_price: amount }];
                let exempt = if super::billing_pdf::is_kso_quote(&state.db, Some(&p.service_line), &[&p.pending_name]).await? { amount } else { 0 };
                let t = calc::compute_totals_exempt(&lines, exempt, p.customer_type == "ENT");
                let company = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
                let due = today + Duration::days(company.due_days(Some(&p.service_line)));
                let (doc_id, number): (Uuid, String) = sqlx::query_as(
                    "INSERT INTO billing_documents (doc_type, customer_id, issue_date, due_date, notes, created_by, subtotal, dpp, vat, stamp_duty, total, service_line, source_doc_id)
                     VALUES ('INV', $1, $2, $3, $4, $5, $6, $7, $8, 0, $9, $10::service_line, $11) RETURNING id, doc_number",
                )
                .bind(p.customer_id)
                .bind(today)
                .bind(due)
                .bind("Service upgrade (pro-rata difference).")
                .bind(actor.map(|a| a.0))
                .bind(t.subtotal)
                .bind(t.dpp)
                .bind(t.vat)
                .bind(t.total)
                .bind(&p.service_line)
                .bind(p.pending_doc_id)
                .fetch_one(&mut *tx)
                .await?;
                sqlx::query("INSERT INTO billing_items (document_id, description, quantity, unit_price, amount, sort_order, line_kind, service_id) VALUES ($1, $2, 1, $3, $3, 0, 'MRC', $4)")
                    .bind(doc_id)
                    .bind(&desc)
                    .bind(amount)
                    .bind(p.id)
                    .execute(&mut *tx)
                    .await?;
                invoice = Some(number);
            }
        }
        audit(
            &mut *tx,
            actor.map(|a| a.0),
            Some(actor.map(|a| a.1).unwrap_or("system")),
            "service.changed",
            "service",
            Some(p.id),
            Some(serde_json::json!({ "from": p.service_name, "to": p.pending_name, "old_price": p.unit_price, "new_price": p.pending_price, "effective": p.pending_from, "invoice": invoice })),
        )
        .await?;
        tx.commit().await?;
        n += 1;
    }
    Ok(n)
}

/// BA ke-2 from Rp10 jt (new monthly price + one-time fee) needs the Direktur.
pub fn approval_kind(doc: &ServiceDoc) -> &str {
    if doc.doc_kind == "BA" && doc.field("change") == "1" {
        let v: i64 = doc.field("new_price").parse::<i64>().unwrap_or(0) + doc.field("otc_amount").parse::<i64>().unwrap_or(0);
        if v >= CHANGE_DIREKTUR_FROM {
            return "BA_DIREKTUR";
        }
    }
    &doc.doc_kind
}

/// Who approves: BAA the Manager (or CTO/Direktur), PKS the Direktur only, everything else the CTO or Direktur.
pub fn can_approve(user: &CurrentUser, kind: &str) -> bool {
    match kind {
        "PKS" | "SPKM" | "BA_DIREKTUR" => user.is_superuser,
        "BAA" => user.caps.noc_manage || user.caps.approve,
        _ => user.caps.approve,
    }
}

/// Steps that follow a signature.
async fn after_signed(state: &AppState, doc: &ServiceDoc, actor: &CurrentUser) -> AppResult<()> {
    let a = (actor.id, actor.email.as_str());
    let line = doc.service_line.clone().unwrap_or_else(|| "NETWORK".into());
    match doc.doc_kind.as_str() {
        "FAB" => {
            // Alur baru: tanpa BA. Biaya instalasi ditagih sesuai cara bayar di SOF; SPK diterbitkan dari SOF
            // (semua lini, termasuk colocation), dan SAC dibuat saat SPK selesai.
            create_otc_invoices(state, doc, "BA", actor).await?;
            // Proyek Managed: MSA ditandatangani sebelum SPK.
            if doc.field("flow") == "PROJECT" {
                ensure_pks(state, doc.customer_id, doc.quotation_id, Some(doc), "MANAGED", Some(a)).await?;
            }
        }
        "BA" if doc.field("change") == "1" => {
            create_otc_invoices(state, doc, "BA", actor).await?;
            apply_or_schedule_change(state, doc, Some(a)).await?;
        }
        "BA" => {
            create_otc_invoices(state, doc, "BA", actor).await?;
            // Device sale without installation: straight to the handover (BAST barang).
            if line == "MANAGED" && doc.field("with_install") == "0" {
                ensure_bast(state, doc, a).await?;
            }
        }
        "BAA" if line == "CLOUD" => {
            // Cloud: services go live and billing starts on the activation date; then the MSA.
            if let Some(q) = doc.quotation_id {
                let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM user_services WHERE quotation_id = $1)").bind(q).fetch_one(&state.db).await?;
                if !exists {
                    create_services(state, doc.customer_id, q, "CLOUD", true).await?;
                }
                let start = NaiveDate::parse_from_str(&doc.field("activation_date"), "%Y-%m-%d").unwrap_or_else(|_| super::staff::local_today(state));
                sqlx::query("UPDATE user_services SET next_invoice_date = $2 WHERE quotation_id = $1 AND status = 'ACTIVE' AND next_invoice_date IS NULL")
                    .bind(q)
                    .bind(start)
                    .execute(&state.db)
                    .await?;
                let root = match doc.parent_id {
                    Some(r) => Some(load(state, r).await?),
                    None => None,
                };
                ensure_pks(state, doc.customer_id, Some(q), root.as_ref(), "CLOUD", Some(a)).await?;
            }
        }
        "BAA" => {
            let days: i64 = doc.field("trial_days").parse().unwrap_or(0);
            if days > 0 {
                let until = (super::staff::local_today(state) + Duration::days(days)).format("%Y-%m-%d").to_string();
                sqlx::query("UPDATE service_docs SET data = jsonb_set(data, '{trial_until}', to_jsonb($2::text)) WHERE id = $1").bind(doc.id).bind(&until).execute(&state.db).await?;
            }
            if let (Some(q), Some(root_id)) = (doc.quotation_id, doc.parent_id) {
                let root = load(state, root_id).await?;
                // Partnership: tanpa uji coba dan SHC; setelah SAC lanjut ke SPK Internet Partnership.
                if root.field("flow") == "PARTNERSHIP" {
                    create_otc_invoices(state, &root, "BAA", actor).await?;
                    let today = super::staff::local_today(state).format("%Y-%m-%d").to_string();
                    let extra = serde_json::json!({ "contract_months": contract_months(state, Some(q)).await?, "start_date": today, "partner_area": "", "partner_share": "" });
                    create_child(state, "SPKM", Some(&root), doc.customer_id, Some(q), &line, extra, Some(a)).await?;
                    return Ok(());
                }
                let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM user_services WHERE quotation_id = $1)").bind(q).fetch_one(&state.db).await?;
                if !exists {
                    create_services(state, doc.customer_id, q, &line, true).await?;
                }
                create_otc_invoices(state, &root, "BAA", actor).await?;
                ensure_bast(state, &root, a).await?;
            }
        }
        "BAST" => bast_signed(state, doc, Some(a)).await?,
        "SPKM" => {
            // SPK Internet Partnership sah: layanan aktif dan tagihan mulai.
            if let Some(q) = doc.quotation_id {
                let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM user_services WHERE quotation_id = $1)").bind(q).fetch_one(&state.db).await?;
                if !exists {
                    create_services(state, doc.customer_id, q, &line, true).await?;
                }
                let months: i32 = doc.field("contract_months").parse().unwrap_or(12);
                let start = NaiveDate::parse_from_str(&doc.field("start_date"), "%Y-%m-%d").unwrap_or_else(|_| super::staff::local_today(state));
                let end = start + chrono::Months::new(months.max(1) as u32);
                sqlx::query("UPDATE user_services SET next_invoice_date = COALESCE(next_invoice_date, $2), activated_at = COALESCE(activated_at, now()), contract_months = $3, contract_end = $4 WHERE quotation_id = $1")
                    .bind(q)
                    .bind(start)
                    .bind(months as i16)
                    .bind(end)
                    .execute(&state.db)
                    .await?;
            }
        }
        "PKS" => {
            let months: i32 = doc.field("contract_months").parse().unwrap_or(12);
            let start = NaiveDate::parse_from_str(&doc.field("start_date"), "%Y-%m-%d").unwrap_or_else(|_| super::staff::local_today(state));
            let end = start + chrono::Months::new(months.max(1) as u32);
            if let Some(q) = doc.quotation_id {
                sqlx::query("UPDATE user_services SET contract_months = $2, contract_end = $3 WHERE quotation_id = $1").bind(q).bind(months as i16).bind(end).execute(&state.db).await?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Setelah BAST sah: layanan aktif, tagihan bulanan mulai dari tanggal serah terima, termin "BAST" ditagih,
/// lalu PKS/MSA (Cloud/Network) atau tindak lanjut sales (Managed).
async fn bast_signed(state: &AppState, doc: &ServiceDoc, a: Option<(Uuid, &str)>) -> AppResult<()> {
    let line = doc.service_line.clone().unwrap_or_else(|| "NETWORK".into());
    let (Some(q), Some(root_id)) = (doc.quotation_id, doc.parent_id) else { return Ok(()) };
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM user_services WHERE quotation_id = $1)").bind(q).fetch_one(&state.db).await?;
    if !exists {
        create_services(state, doc.customer_id, q, &line, true).await?;
    }
    // Monthly billing starts at the BAST (pro-rata to the next 1st).
    let start = NaiveDate::parse_from_str(&doc.field("handover_date"), "%Y-%m-%d").unwrap_or_else(|_| super::staff::local_today(state));
    sqlx::query("UPDATE user_services SET next_invoice_date = $2, activated_at = COALESCE(activated_at, now()) WHERE quotation_id = $1 AND status = 'ACTIVE' AND next_invoice_date IS NULL")
        .bind(q)
        .bind(start)
        .execute(&state.db)
        .await?;
    let root = load(state, root_id).await?;
    create_otc_invoices_by(state, &root, "BAST", a).await?;
    if line == "MANAGED" {
        let due = super::staff::local_today(state) + chrono::Months::new(3);
        sqlx::query("INSERT INTO sales_followups (customer_id, source_doc_id, due_date, note) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING")
            .bind(doc.customer_id)
            .bind(doc.id)
            .bind(due)
            .bind(format!("{} — {}", doc.doc_number.clone().unwrap_or_default(), doc.customer_name))
            .execute(&state.db)
            .await?;
    } else {
        ensure_pks(state, doc.customer_id, doc.quotation_id, Some(&root), &line, a).await?;
    }
    Ok(())
}

/// BAST otomatis Wise Network (kanvas): uji coba habis tanpa tiket keluhan terbuka → BAST sah otomatis, tagihan bulanan mulai.
/// Tiket yang masih terbuka menahan BAST; setelah tiket ditutup uji coba diperpanjang 3 hari.
pub async fn run_auto_bast(state: &AppState) -> AppResult<u32> {
    let today = super::staff::local_today(state);
    let due: Vec<(Uuid, NaiveDate, DateTime<Utc>)> = sqlx::query_as(
        "SELECT b.id, (a.data->>'trial_until')::date, COALESCE(a.approved_at, a.created_at)
         FROM service_docs b JOIN service_docs a ON a.parent_id = b.parent_id AND a.doc_kind = 'BAA' AND a.status = 'SIGNED'
         WHERE b.doc_kind = 'BAST' AND b.status IN ('DRAFT', 'PENDING_APPROVAL') AND b.service_line = 'NETWORK'
           AND COALESCE(a.data->>'trial_until', '') <> '' AND (a.data->>'trial_until')::date <= $1",
    )
    .bind(today)
    .fetch_all(&state.db)
    .await?;
    let mut n = 0;
    for (id, until, since) in due {
        let doc = load(state, id).await?;
        let (open, last_closed): (bool, Option<DateTime<Utc>>) = sqlx::query_as(
            "SELECT bool_or(status IN ('OPEN', 'IN_PROGRESS')) IS TRUE, max(updated_at) FILTER (WHERE status NOT IN ('OPEN', 'IN_PROGRESS'))
             FROM tickets WHERE customer_id = $1 AND created_at >= $2",
        )
        .bind(doc.customer_id)
        .bind(since)
        .fetch_one(&state.db)
        .await?;
        if open {
            continue;
        }
        let mut handover = until;
        if let Some(c) = last_closed {
            let extended = c.with_timezone(&chrono::FixedOffset::east_opt(state.cfg.tz_offset_hours * 3600).unwrap_or_else(|| chrono::FixedOffset::east_opt(7 * 3600).expect("offset"))).date_naive() + Duration::days(3);
            if extended > today {
                continue;
            }
            handover = handover.max(extended);
        }
        let res = sqlx::query(
            "UPDATE service_docs SET status = 'SIGNED', signed_via = 'AUTO', signed_at = now(), approved_at = now(),
                    data = data || jsonb_build_object('handover_date', $2::text, 'auto_signed', '1')
             WHERE id = $1 AND status IN ('DRAFT', 'PENDING_APPROVAL')",
        )
        .bind(id)
        .bind(handover.format("%Y-%m-%d").to_string())
        .execute(&state.db)
        .await?;
        if res.rows_affected() != 1 {
            continue;
        }
        let doc = load(state, id).await?;
        bast_signed(state, &doc, None).await?;
        let body = format!(
            "{} · Masa uji coba selesai tanpa kendala; SHC disahkan otomatis per {}. Penagihan bulanan dimulai dari tanggal tersebut.",
            doc.doc_number.clone().unwrap_or_default(),
            handover.format("%d/%m/%Y")
        );
        notify_user(state, doc.customer_user_id, "Handover report signed automatically", &body, &format!("/user/docs/{}", doc.id)).await?;
        audit(&state.db, None, None, "doc.bast_auto", "service_doc", Some(id), Some(serde_json::json!({ "number": doc.doc_number, "handover_date": handover }))).await?;
        n += 1;
    }
    Ok(n)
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
    // Wise Cloud (colocation / dedicated server) berada di data center kami: tanpa alamat, peta, atau tikor.
    let cloud = doc.service_line.as_deref() == Some("CLOUD");
    let colo = match doc.quotation_id {
        Some(q) if cloud => sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM billing_items WHERE document_id = $1 AND description ILIKE '%colocation%')").bind(q).fetch_one(&state.db).await?,
        _ => false,
    };
    let address = if cloud { String::new() } else { address };
    let devices = if colo { f.device_list.lines().map(squash).filter(|l| !l.is_empty()).take(20).collect::<Vec<_>>().join("\n").chars().take(1000).collect::<String>() } else { String::new() };
    if submit && cloud && (!len_between(&pic, 2, 120) || !valid_phone(&phone)) {
        return Err(AppError::flash(back, "Fill in the contact name and a valid phone number."));
    }
    if submit && colo && devices.is_empty() {
        return Err(AppError::flash(back, "List the devices that will be brought to the data center."));
    }
    if submit && !cloud && (!len_between(&address, 10, 400) || !len_between(&pic, 2, 120) || !valid_phone(&phone)) {
        return Err(AppError::flash(back, "Fill in the installation address, the site contact and a valid phone number."));
    }
    if submit {
        crate::util::check_field("Site contact", "billing_name", &pic).map_err(|m| AppError::flash(back, m))?;
        crate::util::check_field("Installation address", "address", &address.replace('\n', " ")).map_err(|m| AppError::flash(back, m))?;
    }
    if address.chars().count() > 400 || pic.chars().count() > 120 || phone.chars().count() > 32 {
        return Err(AppError::flash(back, "Some fields are too long."));
    }
    let coords = match parse_coords(if cloud { "" } else { &f.site_coords }) {
        Some((lat, lng)) => format!("{lat:.6}, {lng:.6}"),
        None if cloud || f.site_coords.trim().is_empty() => String::new(),
        None => return Err(AppError::flash(back, "Coordinates must look like -6.208815, 106.829437 (latitude, longitude).")),
    };
    // Alur baru (tanpa BA): jadwal pemasangan dan cara bayar biaya instalasi diisi di Formulir Berlangganan.
    let has_otc: bool = match doc.quotation_id {
        Some(q) => sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM billing_items WHERE document_id = $1 AND line_kind <> 'MRC' AND amount > 0)").bind(q).fetch_one(&state.db).await?,
        None => false,
    };
    let date = f.install_date.trim();
    let time = f.install_time.trim();
    if !date.is_empty() {
        let d = NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|_| AppError::flash(back, "Enter a valid installation date."))?;
        if submit && d < super::staff::local_today(state) {
            return Err(AppError::flash(back, "The installation date cannot be in the past."));
        }
    }
    if !time.is_empty() && chrono::NaiveTime::parse_from_str(time, "%H:%M").is_err() {
        return Err(AppError::flash(back, "Enter a valid installation time."));
    }
    if submit && date.is_empty() {
        return Err(AppError::flash(back, "Choose the preferred installation date."));
    }
    // Managed proyek & Partnership: lunas atau 50 · 30 · 20. Network General/Transit: lunas atau DP 70% + 30%.
    let flow = doc.field("flow");
    // Proyek: pilihan sudah diambil saat penawaran disetujui; tetap dipakai bila formulir tidak mengirim pilihan.
    let kept = doc.field("otc_terms");
    let choice = if f.otc_terms.trim().is_empty() && flow == "PROJECT" { kept.as_str() } else { f.otc_terms.trim() };
    let terms = match choice {
        "STAGED" if has_otc && matches!(flow.as_str(), "PROJECT" | "PARTNERSHIP") => "STAGED",
        "DP70" if has_otc && flow.is_empty() && doc.service_line.as_deref() == Some("NETWORK") => "DP70",
        _ => "FULL",
    };
    let mut data = serde_json::json!({
        "install_address": address, "site_pic": pic, "site_phone": phone, "site_coords": coords,
        "device_list": devices, "install_date": date, "install_time": time, "otc_terms": terms, "otc_custom": "", "otc_interval": "30", "otc_due_date": "", "flow": flow
    });
    // Isian teknis (pelanggan) dan "Dari Kami" (staf saja; nilai lama tetap bila pelanggan menyimpan).
    if doc.service_line.as_deref() == Some("NETWORK") {
        let clip = |v: &str, n: usize| v.lines().map(squash).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n").chars().take(n).collect::<String>();
        let mtu = f.tech_mtu.trim();
        if !mtu.is_empty() && !mtu.parse::<u32>().map(|m| (576..=9216).contains(&m)).unwrap_or(false) {
            return Err(AppError::flash(back, "MTU must be a number between 576 and 9216."));
        }
        let rdns: Vec<String> = f.tech_rdns.lines().map(squash).filter(|l| !l.is_empty()).collect();
        if rdns.len() > 5 {
            return Err(AppError::flash(back, "Enter at most 5 reverse DNS entries."));
        }
        let map = data.as_object_mut().expect("object");
        for (k, v, n) in [
            ("tech_ip_mode", &f.tech_ip_mode, 20), ("tech_jumbo", &f.tech_jumbo, 10), ("tech_mtu", &f.tech_mtu, 5), ("tech_ipv6", &f.tech_ipv6, 10),
            ("bgp_asn", &f.bgp_asn, 20), ("bgp_asset", &f.bgp_asset, 80), ("bgp_prefix", &f.bgp_prefix, 600), ("bgp_down_asn", &f.bgp_down_asn, 200),
            ("bgp_down_prefix", &f.bgp_down_prefix, 600), ("site_name", &f.site_name, 160), ("site_building", &f.site_building, 160),
            ("site_device", &f.site_device, 160), ("site_backup", &f.site_backup, 160), ("site_bm", &f.site_bm, 160), ("site_hours", &f.site_hours, 160),
            ("site_rules", &f.site_rules, 200),
        ] {
            map.insert(k.into(), clip(v, n).into());
        }
        map.insert("tech_rdns".into(), rdns.join("\n").chars().take(600).collect::<String>().into());
        let staff_keys = [
            ("tech_type", &f.tech_type), ("tech_routing", &f.tech_routing), ("tech_capacity", &f.tech_capacity), ("tech_media", &f.tech_media),
            ("tech_p2p", &f.tech_p2p), ("tech_public", &f.tech_public), ("tech_vlan", &f.tech_vlan), ("tech_port", &f.tech_port),
            ("tech_iface", &f.tech_iface), ("sla", &f.sla), ("term_pop", &f.term_pop), ("term_path", &f.term_path), ("term_ix", &f.term_ix), ("term_port", &f.term_port),
            ("bhp_pct", &f.bhp_pct), ("uso_pct", &f.uso_pct),
        ];
        if actor.is_staff && [&f.bhp_pct, &f.uso_pct].iter().any(|v| !crate::settings::valid_pct(v)) {
            return Err(AppError::flash(back, "BHP and USO are percentages from 0 to 100."));
        }
        for (k, v) in staff_keys {
            let val = if actor.is_staff { clip(v, 120) } else { doc.field(k) };
            map.insert(k.into(), val.into());
        }
    }
    let months = f.contract_months.trim();
    if !months.is_empty() && !months.parse::<i64>().is_ok_and(|m| (1..=120).contains(&m)) {
        return Err(AppError::flash(back, "Contract length is 1 to 120 months."));
    }
    data["contract_months"] = if actor.is_staff { months.to_string() } else { doc.field("contract_months") }.into();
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
    let title = match doc.doc_kind.as_str() {
        "FAB" => "Subscription form signed",
        _ => "Document signed",
    };
    notify_roles(state, &["direktur", "cto", "manager", "admin"], title, &format!("{number} · {}", doc.customer_name), &format!("/backend/docs/{}", doc.id)).await?;
    let signed = load(state, doc.id).await?;
    after_signed(state, &signed, actor).await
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
    // Berita Acara lama (isian manual) tidak dipakai lagi; yang tersisa hanya catatan pesanan otomatis.
    let rows: Vec<ServiceDoc> = sqlx::query_as(&format!("{DOC_SQL} WHERE s.doc_kind <> 'BA' OR COALESCE(s.data->>'auto', '') = '1' ORDER BY s.created_at DESC LIMIT 500")).fetch_all(&state.db).await?;
    let count = |s: &str| rows.iter().filter(|r| r.status == s).count();
    let other: i64 = sqlx::query_scalar("SELECT count(*) FROM contracts").fetch_one(&state.db).await?;
    let counts = context! { all => rows.len(), draft => count("DRAFT"), pending => count("PENDING_APPROVAL"), approved => count("APPROVED"), signed => count("SIGNED"), other };
    let docs: Vec<&ServiceDoc> = rows
        .iter()
        .filter(|r| status == "ALL" || r.status == status)
        .filter(|r| search.is_empty() || format!("{} {} {}", r.doc_number.clone().unwrap_or_default(), r.customer_code, r.customer_name).to_lowercase().contains(&search))
        .collect();
    page(&state, &headers, Some(&user), "staff/docs.html", context! { title => "Service Documents", subtitle => "SOF, SAC, SHC, MSA", docs, counts, status, search }).await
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
    let installs = doc.field("with_install") != "0";
    let wo_root = matches!(doc.doc_kind.as_str(), "BA" | "FAB");
    // None = dokumen ini tidak bisa diterbitkan SPK (mis. SAC, SHC, MSA, SPK Internet Partnership): tombolnya tidak ditampilkan.
    let technicians = if wo_root && doc.status == "SIGNED" && user.caps.noc_manage && installs { Some(super::spk::technicians(&state).await?) } else { None };
    let paid = if wo_root { first_instalment_paid(&state, id).await? } else { true };
    let variant = fab_variant(&state, doc.service_line.as_deref(), &items).await?;
    page(
        &state,
        &headers,
        Some(&user),
        "doc_view.html",
        context! { title, subtitle => label, doc, items, staff => true, back => "/backend/docs", children, invoices, work_orders, technicians, can_approve => can_approve(&user, approval_kind(&doc)), paid, variant, peering_asn => crate::settings::CompanySettings::load(&state.db, &state.cfg).await?.peering_asn },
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
    let doc = load(&state, id).await?;
    if !can_approve(&user, approval_kind(&doc)) {
        return Err(AppError::flash(back, match approval_kind(&doc) {
            "PKS" => "The master service agreement is approved by the Administrator.",
            "SPKM" => "The Internet Partnership work order is approved by the Administrator.",
            "BA_DIREKTUR" => "Changes from Rp 10.000.000 are approved by the Administrator.",
            _ => "Documents are approved by C Level or the Administrator.",
        }));
    }
    if doc.status != "PENDING_APPROVAL" {
        return Err(AppError::flash(back, "This document is not awaiting approval."));
    }
    let note: String = f.note.trim().chars().take(1000).collect();
    let number = doc.doc_number.clone().unwrap_or_default();
    match f.action.as_str() {
        "approve" => {
            sqlx::query("UPDATE service_docs SET status = 'APPROVED', approved_by = $2, approved_at = now(), approved_name = NULLIF($3, ''), revision_note = NULL WHERE id = $1 AND status = 'PENDING_APPROVAL'")
                .bind(id)
                .bind(user.id)
                .bind(&user.full_name)
                .execute(&state.db)
                .await?;
            audit(&state.db, Some(user.id), Some(&user.email), "doc.approved", "service_doc", Some(id), None).await?;
            let title = match doc.doc_kind.as_str() {
                "FAB" => "Subscription form ready to sign",
                _ => "Document ready to sign",
            };
            notify_user(&state, doc.customer_user_id, title, &number, &format!("/user/docs/{id}")).await?;
            Ok(redirect_ok(&back, "Approved. The customer has been asked to sign."))
        }
        "reject" => {
            if note.is_empty() {
                return Err(AppError::flash(back, "Write what must be corrected."));
            }
            sqlx::query("UPDATE service_docs SET status = 'DRAFT', revision_note = $2 WHERE id = $1 AND status = 'PENDING_APPROVAL'").bind(id).bind(&note).execute(&state.db).await?;
            audit(&state.db, Some(user.id), Some(&user.email), "doc.returned", "service_doc", Some(id), Some(serde_json::json!({ "note": note }))).await?;
            if doc.doc_kind != "FAB" {
                notify_roles(&state, &["manager", "cto", "direktur"], "Document needs a correction", &format!("{number} · {note}"), &format!("/backend/docs/{id}")).await?;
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
        return Err(AppError::flash(back, "Documents are cancelled by C Level or the Administrator."));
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
    let variant = fab_variant(&state, doc.service_line.as_deref(), &items).await?;
    page(&state, &headers, Some(&user), "doc_view.html", context! { title, subtitle => label, doc, items, staff => false, back => "/user/contracts", variant, peering_asn => crate::settings::CompanySettings::load(&state.db, &state.cfg).await?.peering_asn }).await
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
        AND s.doc_kind <> 'BA'
        AND (s.doc_kind = 'FAB' OR s.status NOT IN ('DRAFT', 'PENDING_APPROVAL')) ORDER BY s.created_at DESC")).bind(customer_id).fetch_all(&state.db).await?)
}

// ───────────── Files ─────────────

fn staff_can_see(user: &CurrentUser) -> bool {
    user.caps.sales || user.caps.legal || user.caps.approve || user.caps.noc
}

/// PDF of a document: staff (sales/legal/approvers) any time; the customer once it is approved.
pub async fn pdf(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let doc = load(&state, id).await?;
    let allowed = if user.is_staff { staff_can_see(&user) } else { doc.customer_user_id == user.id && matches!(doc.status.as_str(), "APPROVED" | "SIGNED") };
    if !allowed || doc.doc_kind == "BA" {
        return Err(AppError::NotFound);
    }
    // Satu bahasa mengikuti akun pengunduh; MSA selalu dua kolom (Inggris | Indonesia).
    let bytes = build_doc_pdf(&state, &doc, &user.language).await?;
    let name = super::billing_pdf::pdf_file_name(doc.doc_number.as_deref(), "document", &doc.customer_name);
    Ok(pdf_response(bytes, &name))
}

/// Language of the customer's account, followed by every printed document.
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

/// The approver's name and signature template (only printed on approved documents).
async fn approver_signature(state: &AppState, doc_id: Uuid) -> AppResult<(Option<String>, Option<crate::signature::SigImage>)> {
    let row: Option<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT s.approved_name, NULLIF(u.full_name, ''), u.signature_path FROM service_docs s LEFT JOIN users u ON u.id = s.approved_by WHERE s.id = $1",
    )
    .bind(doc_id)
    .fetch_optional(&state.db)
    .await?;
    let Some((approved_name, full_name, path)) = row else { return Ok((None, None)) };
    let image = match path {
        Some(p) => match state.storage.read(&p).await {
            Ok(bytes) => tokio::task::spawn_blocking(move || crate::signature::decode_png(&bytes).ok()).await.ok().flatten(),
            Err(_) => None,
        },
        None => None,
    };
    Ok((approved_name.or(full_name), image))
}

async fn build_doc_pdf(state: &AppState, doc: &ServiceDoc, lang: &str) -> AppResult<Vec<u8>> {
    // Dokumen kontrak dicetak dua bahasa (Indonesia + Inggris) dalam satu file.
    let t = |s: &str| bi(&i18n::tr_in("id", s), s);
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
    let kind = doc.doc_kind.as_str();
    let ba = kind != "FAB";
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
        // Formulir Berlangganan (kanvas): data penanggung jawab dan legalitas lengkap (migrasi 0026/0027).
        let x: (Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>) = sqlx::query_as(
            "SELECT NULLIF(concat_ws(', ', director_birth_place, to_char(director_birth_date, 'DD-MM-YYYY')), ''),
                    NULLIF(concat_ws(' · ', director_position, director_phone, director_email), ''),
                    website,
                    NULLIF(concat_ws(' · ', akta_pendirian_no, to_char(akta_pendirian_date, 'DD-MM-YYYY'), akta_pendirian_notary), ''),
                    CASE WHEN no_akta_perubahan THEN '-' ELSE NULLIF(concat_ws(' · ', akta_perubahan_no, to_char(akta_perubahan_date, 'DD-MM-YYYY'), akta_perubahan_notary), '') END,
                    to_char(kemenkumham_sk_date, 'DD-MM-YYYY')
             FROM customers WHERE id = $1",
        )
        .bind(doc.customer_id)
        .fetch_one(&state.db)
        .await?;
        for (label, v) in [
            (t("Place / Date of Birth"), x.0),
            (t("Position · Mobile · Email"), x.1),
            (t("Website"), x.2),
            (t("Deed of Establishment"), x.3),
            (t("Amendment Deed"), x.4),
            (t("SK Date"), x.5),
        ] {
            if let Some(v) = v {
                customer_rows.push((label, v));
            }
        }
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
    let cloud = doc.service_line.as_deref() == Some("CLOUD");
    let mut site_rows = vec![
        (t("Installation address"), if cloud { "Data Center Wise Cloud".to_string() } else { doc.field("install_address").replace('\n', ", ") }),
        (t("Site contact"), doc.field("site_pic")),
        (t("Site contact phone"), doc.field("site_phone")),
    ];
    if !doc.field("site_coords").is_empty() {
        site_rows.insert(1, (t("Coordinates"), doc.field("site_coords")));
    }
    let quote_no = doc.quotation_number.clone().unwrap_or_default();
    // SAC/SHC/MSA (kanvas): data pelanggan cukup di blok Kepada.
    let cert = matches!(kind, "BAA" | "BAST" | "PKS" | "SPKM");
    let mut sections = Vec::new();
    if !cert {
        sections.push((t("Customer data"), customer_rows));
        if !contact_rows.is_empty() && !ba {
            sections.push((t("Contacts"), contact_rows));
        }
        sections.push((t("Installation site"), site_rows));
    }
    let mut to_lines: Vec<String> = opt(&c.address).lines().map(str::to_string).collect();
    if ent {
        if let Some(n) = c.npwp_number.clone().filter(|n| !n.is_empty()) {
            to_lines.push(format!("NPWP {n}"));
        }
    }
    let company = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
    let legal_email = company.legal_email();
    let dmy = |d: &str| NaiveDate::parse_from_str(d, "%Y-%m-%d").map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_else(|_| "-".into());
    let line_name = match doc.service_line.as_deref() {
        Some("CLOUD") => "Wise Cloud",
        Some("MANAGED") => "Wise Managed",
        _ => "Wise Network",
    };
    let kind_terms: Vec<String>;
    let mut show_items = false;
    let mut facts: Vec<(String, String)> = Vec::new();
    let intro: Option<String> = None;
    let tables: Vec<FormTable> = Vec::new();
    let mut articles: Vec<(String, String)> = Vec::new();
    let mut closing: Option<String> = None;
    const MON_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    // Tanggal di isian memakai bulan Indonesia; `dmy_bi` untuk kalimat dua bahasa.
    let parse = |d: &str| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok();
    let dmy_bi = |d: &str| parse(d).map(|d| bi(&format!("{:02} {} {}", d.day(), i18n::tr_in("id", MON_EN[d.month0() as usize]), d.year()), &format!("{:02} {} {}", d.day(), MON_EN[d.month0() as usize], d.year()))).unwrap_or_else(|| "-".into());
    let change = kind == "BA" && doc.field("change") == "1";
    match kind {
        // SAC & SHC disusun di `cert_docs` (blok bernomor).
        "BAA" | "BAST" => kind_terms = Vec::new(),
        "PKS" => {
            // Kanvas PERJANJIAN KERJA SAMA: 12 pasal, kotak paraf di setiap halaman.
            let months: i64 = doc.field("contract_months").parse().unwrap_or(12);
            let start = NaiveDate::parse_from_str(&doc.field("start_date"), "%Y-%m-%d").ok();
            let end = start.map(|d| d + chrono::Months::new(months.max(1) as u32) - Duration::days(1));
            let long = |d: Option<NaiveDate>| d.map(|d| dmy_bi(&d.format("%Y-%m-%d").to_string())).unwrap_or_else(|| "-".into());
            facts.push((t("Service line"), line_name.to_string()));
            facts.push((t("Validity"), format!("{} – {}", long(start), long(end))));
            let head = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
            let sof = match doc.parent_id {
                Some(id) => Some(load(state, id).await?),
                None => None,
            };
            let transit = doc.service_line.as_deref() == Some("NETWORK") && items.iter().any(|i| i.description.to_lowercase().contains("transit"));
            let sla = sla_for(doc.service_line.as_deref(), transit, &sof.map(|d| d.field("sla")).unwrap_or_default());
            let due = (head.due_days(Some("CLOUD")), head.due_days(Some("NETWORK")), head.due_days(Some("MANAGED")));
            articles = msa_articles(&long(end), &end.map(|d| format!("{:02} {} {}", d.day(), MON_EN[d.month0() as usize], d.year())).unwrap_or_else(|| "-".into()), due, sla.as_deref(), months);
            closing = Some(bi("Demikian perjanjian ini dibuat dan disetujui oleh para pihak.", "This agreement is made and approved by the parties."));
            kind_terms = Vec::new();
        }
        "SPKM" => {
            // SPK Internet Partnership (draf, wajib direview legal): mitra bekerja sebagai agen kami.
            let months: i64 = doc.field("contract_months").parse().unwrap_or(12);
            let start = NaiveDate::parse_from_str(&doc.field("start_date"), "%Y-%m-%d").ok();
            let end = start.map(|d| d + chrono::Months::new(months.max(1) as u32) - Duration::days(1));
            let long = |d: Option<NaiveDate>| d.map(|d| dmy_bi(&d.format("%Y-%m-%d").to_string())).unwrap_or_else(|| "-".into());
            facts.push((t("Service line"), format!("{line_name} · Internet Partnership")));
            facts.push((t("Validity"), format!("{} – {}", long(start), long(end))));
            sections.push((t("Internet Partnership"), vec![(t("Partnership area"), doc.field("partner_area")), (t("Partner fee"), doc.field("partner_share").replace('\n', "; ")), (t("Reference"), quote_no.clone())]));
            articles = spkm_articles();
            closing = Some(bi("Demikian surat perintah kerja ini dibuat dan disetujui oleh para pihak.", "This work order is made and approved by the parties."));
            kind_terms = Vec::new();
        }
        _ => {
            sections.push((t("Service"), vec![(t("Quotation"), quote_no.clone()), (t("Service line"), line_name.to_string())]));
            show_items = true;
            let cloud = doc.service_line.as_deref() == Some("CLOUD");
            if !doc.field("install_date").is_empty() {
                let time = doc.field("install_time");
                sections.push((
                    if cloud { t("Activation schedule") } else { t("Installation schedule") },
                    vec![(t("Date"), dmy(&doc.field("install_date"))), (t("Time"), if time.is_empty() { "-".into() } else { format!("{time} WIB") })],
                ));
            }
            let otc_total: i64 = items.iter().filter(|i| i.line_kind != "MRC").map(|i| i.amount).sum();
            if otc_total > 0 {
                let plan = termin_plan(&doc.field("otc_terms"), "", &doc.field("flow"));
                let gross = |v: i64| crate::calc::compute_totals(&[Line { description: String::new(), quantity: Decimal::ONE, unit_price: v }], ent).total;
                let pcts: Vec<i64> = plan.iter().map(|(p, _)| *p).collect();
                let parts = split_amount(gross(otc_total), &pcts);
                let mut rows = vec![(t("Installation fee (OTC)"), format!("{} {}", crate::render::format_idr(gross(otc_total)), if ent { t("incl. VAT") } else { String::new() }).trim().to_string())];
                let n = plan.len();
                for (i, ((p, when), part)) in plan.iter().zip(parts.iter()).enumerate() {
                    let due = match *when {
                        "BA" => t("before installation"),
                        "SPK" => t("when the work order is issued"),
                        "BAA" => t("after the activation report (SAC)"),
                        _ => t("after the handover report (SHC)"),
                    };
                    let label = if n == 1 { t("Paid in full") } else { format!("{} {}/{} ({p}%)", t("Instalment"), i + 1, n) };
                    rows.push((label, format!("{} · {due}", crate::render::format_idr(*part))));
                }
                sections.push((t("Installation payment"), rows));
            }
            kind_terms = vec![
                format!("{} {}.", t("This form is part of quotation"), quote_no),
                t("The customer confirms that the data above is correct."),
                if cloud {
                    t("Monthly fees (MRC) are invoiced from the activation report (SAC); one-time fees are invoiced after this form is signed.")
                } else {
                    t("The installation fee (OTC) is invoiced after this form is signed, per the payment above; monthly fees (MRC) are invoiced from the handover report (SHC).")
                },
                if cloud { t("The service is activated on the schedule above.") } else { t("Installation takes place on the schedule above; the customer gives the team access to the site.") },
            ];
        }
    }
    let mut totals = Vec::new();
    if let Some(q) = &quote {
        totals.push((t("Subtotal"), q.subtotal, false));
        if ent && q.vat > 0 {
            let partial = q.dpp + 1 < q.subtotal * 11 / 12;
            totals.push((t(if partial { "Installation DPP (11/12)" } else { "DPP (11/12)" }), q.dpp, false));
            totals.push((t(if partial { "Installation PPN 12%" } else { "PPN 12%" }), q.vat, false));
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
    let pdf_items: Vec<_> = if show_items {
        items
            .iter()
            .filter(|i| kind != "PKS" || i.line_kind == "MRC")
            .map(|i| (kind_name(&i.line_kind).to_string(), i.description.clone(), i.quantity.normalize().to_string(), i.unit_price, i.amount))
            .collect()
    } else {
        Vec::new()
    };
    let approved = matches!(doc.status.as_str(), "APPROVED" | "SIGNED");
    let (internal_caption, internal_role) = match kind {
        "BAA" => (t("Sincerely,"), "Manager"),
        "PKS" | "SPKM" => (t("Sincerely,"), "Direktur"),
        _ => (t("Sincerely,"), "CTO"),
    };
    let internal_role = if approval_kind(doc) == "BA_DIREKTUR" { "Direktur" } else { internal_role };
    let internal_role = if internal_role == "Direktur" { bi("Direktur", "Director") } else { internal_role.to_string() };
    let (approver_name, mut image) = if approved { approver_signature(state, doc.id).await? } else { (None, None) };
    // SAC/SHC/MSA (kanvas): Pihak Pertama (kita, kiri) | Pihak Kedua (pelanggan, kanan); SHC otomatis → catatan disahkan otomatis.
    let cert_signers = if cert {
        let auto_note = (kind == "BAST" && doc.field("auto_signed") == "1")
            .then(|| format!("{} {} · {}", t("Approved automatically"), dmy_bi(&doc.field("handover_date")), t("the trial ended without complaints.")));
        let goods = kind == "BAST" && doc.service_line.as_deref() == Some("MANAGED");
        vec![
            Signer {
                caption: if goods { t("Handed over by") } else { t("First Party") },
                org: company.seller_name(ent),
                name: approver_name.clone().unwrap_or_else(|| if auto_note.is_some() { bi("Sistem Wise Zone", "Wise Zone System") } else { String::new() }),
                role: if matches!(kind, "PKS" | "SPKM") { bi("Direktur", "Director") } else if auto_note.is_some() && approver_name.is_none() { t("approved automatically") } else { "Chief Technology Officer".into() },
                stamp: false,
                note: None,
                image: image.take(),
            },
            Signer {
                caption: if goods { t("Received by") } else { t("Second Party") },
                org: doc.customer_name.clone(),
                name: doc.signed_name.clone().unwrap_or_else(|| if ent { opt(&c.director_name) } else { opt(&c.full_name) }),
                role: if ent { t("Director") } else { String::new() },
                stamp: ent && matches!(kind, "PKS" | "SPKM"),
                note: auto_note,
                image: None,
            },
        ]
    } else {
        Vec::new()
    };
    let personal_note = if ent {
        None
    } else if let (Some(name), Some(at)) = (doc.signed_name.clone(), doc.signed_at) {
        Some(format!("{} {name} · {}", t("Approved electronically by"), at.format("%d/%m/%Y %H:%M UTC")))
    } else {
        Some(t("Approved with the Agree button in the Wise Zone portal."))
    };
    let title_base = match kind {
        "BA" if change => t("SERVICE CHANGE AGREEMENT"),
        "BA" => t("BERITA ACARA"),
        "BAA" => "SERVICE ACTIVATION CERTIFICATE".into(),
        "BAST" => "SERVICE HANDOVER CERTIFICATE".into(),
        "PKS" => "MASTER SERVICE AGREEMENT".into(),
        "SPKM" => "INTERNET PARTNERSHIP WORK ORDER".into(),
        _ => "SERVICE ORDER FORM".into(),
    };
    let fdoc = FormDoc {
        bilingual: true,
        title: if approved { title_base } else { format!("{title_base} {}", bi("(DRAF)", "(DRAFT)")) },
        number: doc.doc_number.clone().unwrap_or_default(),
        line: doc.service_line.clone().or_else(|| Some("NETWORK".into())),
        email: Some(legal_email.clone()),
        issue_date: doc.approved_at.unwrap_or(doc.created_at).with_timezone(&chrono::FixedOffset::east_opt(state.cfg.tz_offset_hours * 3600).unwrap_or_else(|| chrono::FixedOffset::east_opt(7 * 3600).expect("offset"))).date_naive(),
        sections,
        items: pdf_items,
        totals: if show_items && kind == "FAB" { totals } else { Vec::new() },
        terms: kind_terms,
        to: cert.then(|| (doc.customer_name.clone(), to_lines.clone())),
        facts,
        intro,
        tables,
        articles,
        closing,
        paraf: matches!(kind, "PKS" | "SPKM"),
        signers: if cert { cert_signers } else { vec![
            Signer {
                caption: t("Customer,"),
                org: doc.customer_name.clone(),
                name: doc.signed_name.clone().unwrap_or_else(|| if ent { opt(&c.director_name) } else { opt(&c.full_name) }),
                role: if ent { t("Director") } else { String::new() },
                stamp: ent && matches!(kind, "FAB" | "PKS" | "SPKM"),
                note: personal_note,
                image: None,
            },
            Signer { caption: internal_caption, org: company.seller_name(ent), name: approver_name.unwrap_or_default(), role: internal_role, stamp: false, note: None, image },
        ] },
        ..Default::default()
    };
    // Formulir Berlangganan (kanvas p-sof*): isi lengkap bernomor, Pernyataan Pelanggan, Pihak Pertama | meterai | Pihak Kedua.
    let mut fdoc = fdoc;
    if kind == "FAB" {
        let (summary, blocks, statement) = sof_content(state, doc, quote.as_ref(), &items, ent).await?;
        fdoc.summary = summary;
        fdoc.blocks = blocks;
        fdoc.sections = Vec::new();
        fdoc.items = Vec::new();
        fdoc.totals = Vec::new();
        fdoc.terms = statement;
        fdoc.terms_title = Some(bi("Pernyataan Pelanggan", "Customer Declaration"));
        let mut ours = fdoc.signers.pop();
        let mut theirs = fdoc.signers.pop();
        if let (Some(o), Some(c)) = (ours.as_mut(), theirs.as_mut()) {
            o.caption = bi("Pihak Pertama", "First Party");
            if o.role == "CTO" {
                o.role = bi("Direktur Teknologi", "Chief Technology Officer");
            }
            c.caption = bi("Pihak Kedua", "Second Party");
        }
        fdoc.signers = [ours, theirs].into_iter().flatten().collect();
        // Nama dan jabatan kami di "Para pihak" sama dengan blok tanda tangan.
        if let (true, Some(SofBlock::Table(tb)), Some(o)) = (ent, fdoc.blocks.get_mut(1), fdoc.signers.first()) {
            for (row, value) in tb.rows.iter_mut().zip([&o.name, &o.role]) {
                if let Some(cell) = row.get_mut(1) {
                    cell.clone_from(value);
                }
            }
        }
    }
    if matches!(kind, "BAA" | "BAST") {
        super::cert_docs::build(state, doc, &items, &c.address, c.npwp_number.as_deref().filter(|_| ent), &mut fdoc).await?;
    }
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

/// SLA ketersediaan sesuai S&K: Managed tanpa SLA; Cloud 99,5%; Network 99%; IP Transit mengikuti paket (isian SOF, bawaan 99,5%).
pub fn sla_for(line: Option<&str>, transit: bool, field: &str) -> Option<String> {
    let own = field.trim().trim_end_matches('%').trim();
    match line {
        Some("MANAGED") => None,
        _ if !own.is_empty() => Some(own.to_string()),
        Some("CLOUD") => Some("99,5".into()),
        _ if transit => Some("99,5".into()),
        _ => Some("99".into()),
    }
}

/// Naskah Perjanjian Kerja Sama (MSA) dari kanvas, 12 pasal. Naskah contoh — wajib direview legal.
fn msa_articles(end: &str, end_en: &str, due: (i64, i64, i64), sla: Option<&str>, months: i64) -> Vec<(String, String)> {
    let en = |t: &str| t.replace("{end}", end_en).replace("{months}", &months.to_string());
    vec![
        (bi("Pasal 1. Definisi", "Article 1. Definitions"), bi(&"\"Layanan\" adalah layanan Wise Cloud, Wise Network, dan Wise Managed yang disediakan Pihak Pertama. \"Formulir Berlangganan\" (SOF) adalah formulir pesanan yang mengikat untuk setiap layanan. \"MRC\" adalah biaya bulanan berulang; \"OTC\" adalah biaya sekali bayar. \"SHC\" adalah berita acara serah terima layanan.".to_string(), &"\"Services\" means the Wise Cloud, Wise Network and Wise Managed services provided by the First Party. \"Subscription Form\" (SOF) is the binding order form for each service. \"MRC\" is the recurring monthly fee; \"OTC\" is the one-time fee. \"SHC\" is the service handover certificate.".to_string())),
        (bi("Pasal 2. Ruang Lingkup", "Article 2. Scope"), bi(&"Perjanjian ini menjadi dasar seluruh pemesanan layanan oleh Pihak Kedua. Rincian layanan, harga, dan jadwal untuk setiap pesanan diatur dalam Surat Penawaran Harga dan SOF yang disetujui, yang merupakan bagian tidak terpisahkan dari perjanjian ini.".to_string(), &"This agreement is the basis of all service orders by the Second Party. The service details, prices and schedule of each order are set out in the approved Quotation and SOF, which form an integral part of this agreement.".to_string())),
        (bi("Pasal 3. Masa Berlaku", "Article 3. Term"), bi(&format!("Perjanjian berlaku sejak tanggal penandatanganan sampai {end} dan diperpanjang otomatis untuk periode {months} bulan berikutnya, kecuali salah satu pihak memberitahukan secara tertulis paling lambat 30 hari sebelum masa berlaku berakhir. Masa kontrak setiap layanan dihitung sejak tanggal SHC."), &en("This agreement is effective from the date of signature until {end} and renews automatically for further periods of {months} months, unless either party gives written notice at least 30 days before the term ends. The contract term of each service is counted from the SHC date."))),
        (bi("Pasal 4. Tagihan & Pembayaran", "Article 4. Invoicing & Payment"), bi(&format!("Faktur tagihan MRC diterbitkan tanggal 1 setiap periode. Jatuh tempo: Wise Cloud {d0} hari, Wise Network {d1} hari, Wise Managed {d2} hari sejak faktur tagihan terbit. OTC ditagihkan sesuai termin pada SOF. Pembayaran ditransfer ke rekening perusahaan Pihak Pertama dengan mencantumkan nomor faktur tagihan. Tagihan yang belum dibayar selama 3 bulan berturut-turut dapat mengakibatkan penangguhan layanan.", d0 = due.0, d1 = due.1, d2 = due.2), &format!("MRC invoices are issued on the 1st of each period. Due dates: Wise Cloud {d0} days, Wise Network {d1} days, Wise Managed {d2} days after the invoice is issued. OTC is billed per the instalments in the SOF. Payment is transferred to the First Party's company account, quoting the invoice number. Invoices unpaid for 3 consecutive months may result in suspension of the service.", d0 = due.0, d1 = due.1, d2 = due.2))),
        match sla {
            Some(v) => (bi("Pasal 5. Tingkat Layanan (SLA)", "Article 5. Service Level (SLA)"), bi(&format!("Pihak Pertama menjamin ketersediaan layanan {v}% per bulan sebagaimana tercantum di SOF, di luar pemeliharaan terjadwal yang diumumkan paling lambat 3 hari sebelumnya. Untuk setiap 0,5% di bawah target, Pihak Kedua berhak atas kredit 5% dari MRC layanan terkait, maksimal 30% per bulan. Klaim kredit diajukan melalui tiket paling lambat 14 hari setelah bulan berjalan."), &format!("The First Party guarantees {}% service availability per month as stated in the SOF, excluding scheduled maintenance announced at least 3 days in advance. For every 0.5% below target, the Second Party is entitled to a credit of 5% of the MRC of the affected service, up to 30% per month. Credit claims are submitted by ticket within 14 days after the month concerned.", v.replace(',', ".")))),
            None => (bi("Pasal 5. Tingkat Layanan", "Article 5. Service Level"), bi("Wise Managed tidak memiliki SLA ketersediaan. Penanganan gangguan dilakukan sesuai ketentuan layanan di SOF.", "Wise Managed carries no availability SLA. Faults are handled per the service terms in the SOF.")),
        },
        (bi("Pasal 6. Kewajiban Pihak Pertama", "Article 6. Obligations of the First Party"), bi(&"Menyediakan layanan sesuai SOF, menjalankan pemantauan jaringan 24/7 melalui NOC, menanggapi tiket gangguan sesuai SLA, serta memberi tahu rencana pemeliharaan yang dapat memengaruhi layanan.".to_string(), &"Provide the services per the SOF, monitor the network 24/7 through the NOC, respond to fault tickets per the SLA, and give notice of maintenance that may affect the services.".to_string())),
        (bi("Pasal 7. Kewajiban Pihak Kedua", "Article 7. Obligations of the Second Party"), bi(&"Membayar tagihan tepat waktu, menyediakan akses lokasi dan daya listrik untuk perangkat, menjaga perangkat milik Pihak Pertama yang dipasang di lokasinya, serta tidak menggunakan layanan untuk kegiatan yang melanggar hukum.".to_string(), &"Pay invoices on time, provide site access and electrical power for the equipment, take care of the First Party's equipment installed at its premises, and not use the services for unlawful activities.".to_string())),
        (bi("Pasal 8. Kerahasiaan", "Article 8. Confidentiality"), bi(&"Para pihak wajib menjaga kerahasiaan informasi yang diperoleh selama kerja sama, termasuk data teknis, harga, dan data pelanggan, selama perjanjian berlaku dan 2 tahun setelah berakhir, kecuali diwajibkan oleh hukum.".to_string(), &"The parties shall keep confidential the information obtained during the cooperation, including technical data, prices and customer data, for the term of this agreement and 2 years after it ends, unless disclosure is required by law.".to_string())),
        (bi("Pasal 9. Keadaan Kahar", "Article 9. Force Majeure"), bi(&"Para pihak dibebaskan dari kewajiban yang tidak dapat dipenuhi akibat keadaan di luar kendali wajar, seperti bencana alam, kebakaran, huru-hara, kebijakan pemerintah, atau gangguan jaringan pihak ketiga berskala luas. Pihak yang terdampak wajib memberi tahu pihak lainnya paling lambat 3 hari sejak kejadian.".to_string(), &"The parties are released from obligations they cannot fulfil due to circumstances beyond reasonable control, such as natural disasters, fire, riots, government policy or large-scale third-party network disruption. The affected party shall notify the other within 3 days of the event.".to_string())),
        (bi("Pasal 10. Penghentian", "Article 10. Termination"), bi(&"Penghentian layanan oleh Pihak Kedua sebelum masa kontrak berakhir dikenai denda 50% x MRC x sisa bulan kontrak, kecuali penghentian yang disebabkan masalah teknis dari Pihak Pertama. Pihak Pertama dapat menghentikan layanan jika Pihak Kedua tidak membayar tagihan setelah penangguhan, atau menggunakan layanan untuk kegiatan yang melanggar hukum. Perangkat milik Pihak Pertama wajib dikembalikan paling lambat 14 hari setelah penghentian.".to_string(), &"Termination of a service by the Second Party before its contract term ends incurs a penalty of 50% x MRC x remaining contract months, unless the termination is caused by technical problems of the First Party. The First Party may terminate a service if the Second Party does not pay after suspension, or uses the service for unlawful activities. The First Party's equipment must be returned within 14 days after termination.".to_string())),
        (bi("Pasal 11. Hukum & Penyelesaian Sengketa", "Article 11. Law & Dispute Resolution"), bi(&"Perjanjian ini tunduk pada hukum Republik Indonesia. Perselisihan diselesaikan secara musyawarah dalam 30 hari; jika tidak tercapai kesepakatan, para pihak memilih Pengadilan Negeri Jakarta Utara.".to_string(), &"This agreement is governed by the law of the Republic of Indonesia. Disputes are settled amicably within 30 days; if no agreement is reached, the parties choose the North Jakarta District Court.".to_string())),
        (bi("Pasal 12. Lain-lain", "Article 12. Miscellaneous"), bi(&"Perubahan atas perjanjian ini hanya sah jika dibuat tertulis dan ditandatangani kedua pihak. Jika salah satu ketentuan dinyatakan tidak berlaku, ketentuan lainnya tetap berlaku. Perjanjian ini dibuat dalam bentuk elektronik dan memiliki kekuatan hukum yang sama dengan dokumen tertulis. Perjanjian ini dibuat dalam Bahasa Indonesia dan Bahasa Inggris; apabila terdapat perbedaan penafsiran, versi Bahasa Indonesia yang berlaku.".to_string(), &"Amendments to this agreement are valid only if made in writing and signed by both parties. If any provision is held invalid, the remaining provisions stay in force. This agreement is made in electronic form and has the same legal force as a written document. It is made in Indonesian and English; if the two differ in meaning, the Indonesian version prevails.".to_string())),
    ]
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

// ───────────── Uji coba Wise Network (kartu "Layanan dalam uji coba") ─────────────

#[derive(Serialize, Clone)]
pub struct TrialInfo {
    pub bast_id: Uuid,
    pub quotation_id: Option<Uuid>,
    pub service_name: String,
    pub service_code: String,
    pub activation: NaiveDate,
    pub until: NaiveDate,
    pub days_total: i64,
    pub day: i64,
    pub pct: i64,
    /// An open ticket holds the automatic handover.
    pub held: bool,
    pub open_tickets: i64,
    /// Date the handover is signed automatically (trial end, or +3 days after the last ticket closed).
    pub auto_date: NaiveDate,
}

/// Running trials: BAST not yet signed, BAA signed with `trial_until`. `customer` or `quotation` narrows it.
pub async fn trials(state: &AppState, customer: Option<Uuid>, quotation: Option<Uuid>) -> AppResult<Vec<TrialInfo>> {
    let rows: Vec<(Uuid, Uuid, Option<Uuid>, NaiveDate, Option<String>, DateTime<Utc>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT b.id, b.customer_id, b.quotation_id, (a.data->>'trial_until')::date, a.data->>'trial_days', COALESCE(a.approved_at, a.created_at),
                (SELECT string_agg(s.service_name, ', ' ORDER BY s.service_code) FROM user_services s WHERE s.quotation_id = b.quotation_id),
                (SELECT string_agg(s.service_code, ', ' ORDER BY s.service_code) FROM user_services s WHERE s.quotation_id = b.quotation_id)
         FROM service_docs b JOIN service_docs a ON a.parent_id = b.parent_id AND a.doc_kind = 'BAA' AND a.status = 'SIGNED'
         WHERE b.doc_kind = 'BAST' AND b.status IN ('DRAFT', 'PENDING_APPROVAL', 'APPROVED') AND b.service_line = 'NETWORK'
           AND COALESCE(a.data->>'trial_until', '') <> ''
           AND ($1::uuid IS NULL OR b.customer_id = $1) AND ($2::uuid IS NULL OR b.quotation_id = $2)
         ORDER BY 4",
    )
    .bind(customer)
    .bind(quotation)
    .fetch_all(&state.db)
    .await?;
    let today = super::staff::local_today(state);
    let tz = chrono::FixedOffset::east_opt(state.cfg.tz_offset_hours * 3600).unwrap_or_else(|| chrono::FixedOffset::east_opt(7 * 3600).expect("offset"));
    let mut out = Vec::new();
    for (bast_id, cust, q, until, days, since, names, codes) in rows {
        let days_total: i64 = days.and_then(|d| d.parse().ok()).filter(|d: &i64| *d > 0).unwrap_or(7);
        let activation = until - Duration::days(days_total);
        let (open, last_closed): (i64, Option<DateTime<Utc>>) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE status IN ('OPEN', 'IN_PROGRESS')), max(updated_at) FILTER (WHERE status NOT IN ('OPEN', 'IN_PROGRESS'))
             FROM tickets WHERE customer_id = $1 AND created_at >= $2",
        )
        .bind(cust)
        .bind(since)
        .fetch_one(&state.db)
        .await?;
        let mut auto_date = until;
        if let Some(c) = last_closed {
            auto_date = auto_date.max(c.with_timezone(&tz).date_naive() + Duration::days(3));
        }
        let day = ((today - activation).num_days()).clamp(0, days_total);
        out.push(TrialInfo {
            bast_id,
            quotation_id: q,
            service_name: names.unwrap_or_default(),
            service_code: codes.unwrap_or_default(),
            activation,
            until,
            days_total,
            day,
            pct: day * 100 / days_total.max(1),
            held: open > 0,
            open_tickets: open,
            auto_date,
        });
    }
    Ok(out)
}

/// The customer approves the handover before the trial ends ("Setujui BAST"): signed in the portal, billing starts today.
pub async fn client_approve_bast(State(state): State<AppState>, Client(user): Client, Path(id): Path<Uuid>) -> AppResult<Response> {
    let back = "/user/dashboard";
    let doc = load(&state, id).await?;
    if doc.customer_user_id != user.id {
        return Err(AppError::NotFound);
    }
    if doc.doc_kind != "BAST" || !matches!(doc.status.as_str(), "DRAFT" | "PENDING_APPROVAL" | "APPROVED") {
        return Err(AppError::flash(back, "This handover report can no longer be approved."));
    }
    if !trials(&state, Some(doc.customer_id), None).await?.iter().any(|t| t.bast_id == id) {
        return Err(AppError::flash(back, "This handover report can no longer be approved."));
    }
    let today = super::staff::local_today(&state);
    let name = if user.full_name.trim().is_empty() { user.email.clone() } else { user.full_name.clone() };
    let res = sqlx::query(
        "UPDATE service_docs SET status = 'SIGNED', signed_via = 'PORTAL', signed_at = now(), signed_by = $3, signed_name = $4, approved_at = COALESCE(approved_at, now()),
                data = data || jsonb_build_object('handover_date', $2::text, 'customer_approved', '1')
         WHERE id = $1 AND status IN ('DRAFT', 'PENDING_APPROVAL', 'APPROVED')",
    )
    .bind(id)
    .bind(today.format("%Y-%m-%d").to_string())
    .bind(user.id)
    .bind(&name)
    .execute(&state.db)
    .await?;
    if res.rows_affected() != 1 {
        return Err(AppError::flash(back, "This handover report can no longer be approved."));
    }
    let doc = load(&state, id).await?;
    bast_signed(&state, &doc, Some((user.id, user.email.as_str()))).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "doc.bast_customer_approved", "service_doc", Some(id), Some(serde_json::json!({ "number": doc.doc_number, "handover_date": today }))).await?;
    notify_roles(&state, &["direktur", "cto", "admin"], "Handover approved by the customer", &format!("{} · {}", doc.doc_number.clone().unwrap_or_default(), doc.customer_name), &format!("/backend/docs/{id}")).await?;
    Ok(redirect_ok(back, "Thank you — the handover is approved and regular billing starts today."))
}

/// "lat, lng" in decimal degrees (pin on the map or typed), within valid ranges.
/// Pasal SPK Internet Partnership, diturunkan dari S&K Partnership (naskah draf).
fn spkm_articles() -> Vec<(String, String)> {
    [
        (("Pasal 1. Penunjukan", "Article 1. Appointment"), ("Pihak Pertama menunjuk Pihak Kedua sebagai agen untuk memasarkan, memasang, dan memelihara layanan atas nama Pihak Pertama di wilayah kerja sama.", "The First Party appoints the Second Party as its agent to market, install and maintain the service on behalf of the First Party in the partnership area.")),
        (("Pasal 2. Tugas Agen", "Article 2. Duties of the Agent"), ("Agen memakai merek Pihak Pertama, memasukkan seluruh pelanggan akhir ke sistem billing Pihak Pertama, dan mengerjakan instalasi serta pemeliharaan sesuai standar Pihak Pertama.", "The Agent uses the First Party's brand, records every end customer in the First Party's billing system, and carries out installation and maintenance to the First Party's standards.")),
        (("Pasal 3. Larangan", "Article 3. Restrictions"), ("Agen tidak boleh menjual layanan internet penyedia lain di wilayah kerja sama, menunjuk agen di bawahnya, atau mengalihkan pelanggan akhir.", "The Agent may not sell another provider's internet service in the partnership area, appoint sub-agents, or move end customers elsewhere.")),
        (("Pasal 4. Fee dan Setoran", "Article 4. Fee and Remittance"), ("Fee agen sesuai ketentuan di atas, dicairkan paling lambat 7 hari sejak pengajuan. Pajak, BHP, dan USO disetor paling lambat setiap akhir bulan sesuai SOF.", "The agent fee is as stated above and is paid within 7 days of the request. Taxes, BHP and USO are remitted by the end of each month as set out in the SOF.")),
        (("Pasal 5. Infrastruktur dan Data", "Article 5. Infrastructure and Data"), ("Infrastruktur yang diserahkan agen menjadi milik Pihak Pertama selama kerja sama. Agen wajib menjaga kerahasiaan dan keamanan data pelanggan.", "Infrastructure handed over by the Agent belongs to the First Party during the partnership. The Agent keeps customer data confidential and secure.")),
        (("Pasal 6. Masa Berlaku dan Pengakhiran", "Article 6. Term and Termination"), ("Berlaku sesuai masa di atas dan dapat diperpanjang berdasarkan evaluasi. Pengakhiran diberitahukan secara tertulis paling lambat 30 hari sebelumnya.", "Valid for the period stated above and renewable after evaluation. Termination requires written notice at least 30 days in advance.")),
    ]
    .into_iter()
    .map(|((h, he), (b, be))| (bi(h, he), bi(b, be)))
    .collect()
}

pub fn parse_coords(s: &str) -> Option<(f64, f64)> {
    let mut it = s.split(|c| c == ',' || c == ';').map(str::trim).filter(|p| !p.is_empty());
    let lat: f64 = it.next()?.parse().ok()?;
    let lng: f64 = it.next()?.parse().ok()?;
    if it.next().is_some() || !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lng) {
        return None;
    }
    Some((lat, lng))
}


// ───────────── Formulir Berlangganan (kanvas p-sof / p-sofn / p-sofnt / p-sofm) ─────────────

/// Ringkasan Pesanan, blok bernomor dan Pernyataan Pelanggan untuk Formulir Berlangganan.
async fn sof_content(
    state: &AppState,
    doc: &ServiceDoc,
    quote: Option<&BillingDoc>,
    items: &[BillingItem],
    ent: bool,
) -> AppResult<(Option<(Vec<(String, String)>, (String, String))>, Vec<SofBlock>, Vec<String>)> {
    let money = crate::render::format_idr;
    let variant = fab_variant(state, doc.service_line.as_deref(), items).await?;
    let network = matches!(variant, "NETWORK" | "TRANSIT");
    let project = doc.field("flow") == "PROJECT";
    let partnership = doc.field("flow") == "PARTNERSHIP";
    let subscription = variant == "MANAGED" && !project;
    let months = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
    let long = |d: NaiveDate| format!("{} {} {}", d.day(), months[d.month0() as usize], d.year());
    let long_en = |d: NaiveDate| format!("{} {} {}", d.day(), ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][d.month0() as usize], d.year());
    let long_bi = |d: NaiveDate| bi(&long(d), &long_en(d));
    let dash = |v: String| if v.trim().is_empty() { "—".to_string() } else { v };
    #[derive(sqlx::FromRow)]
    struct C {
        customer_code: String,
        company_name: Option<String>,
        full_name: Option<String>,
        npwp_number: Option<String>,
        nib_number: Option<String>,
        kemenkumham_sk: Option<String>,
        kemenkumham_sk_date: Option<NaiveDate>,
        director_name: Option<String>,
        director_ktp_number: Option<String>,
        ktp_number: Option<String>,
        director_birth_place: Option<String>,
        director_birth_date: Option<NaiveDate>,
        director_ktp_address: Option<String>,
        director_position: Option<String>,
        director_phone: Option<String>,
        director_email: Option<String>,
        address: Option<String>,
        phone: Option<String>,
        verified_email: String,
        city: Option<String>,
        province: Option<String>,
        postal_code: Option<String>,
        business_type: Option<String>,
        company_group: Option<String>,
        org_level: Option<String>,
        billing_address: Option<String>,
        website: Option<String>,
        akta_pendirian_no: Option<String>,
        akta_pendirian_date: Option<NaiveDate>,
        akta_pendirian_notary: Option<String>,
        akta_perubahan_no: Option<String>,
        akta_perubahan_date: Option<NaiveDate>,
        akta_perubahan_notary: Option<String>,
        no_akta_perubahan: Option<bool>,
    }
    let c: C = sqlx::query_as(
        "SELECT customer_code, company_name, full_name, npwp_number, nib_number, kemenkumham_sk, kemenkumham_sk_date, director_name, director_ktp_number,
                ktp_number, director_birth_place, director_birth_date, director_ktp_address, director_position, director_phone, director_email,
                address, phone, verified_email, city, province, postal_code, business_type, company_group, org_level, billing_address, website,
                akta_pendirian_no, akta_pendirian_date, akta_pendirian_notary, akta_perubahan_no, akta_perubahan_date, akta_perubahan_notary, no_akta_perubahan
         FROM customers WHERE id = $1",
    )
    .bind(doc.customer_id)
    .fetch_one(&state.db)
    .await?;
    let o = |v: &Option<String>| v.clone().unwrap_or_default();
    // ── Ringkasan Pesanan
    let manager: Option<String> = match doc.quotation_id {
        Some(q) => sqlx::query_scalar("SELECT NULLIF(u.full_name, '') FROM billing_documents d JOIN users u ON u.id = d.created_by WHERE d.id = $1").bind(q).fetch_optional(&state.db).await?.flatten(),
        None => None,
    };
    let line_name = match variant {
        "CLOUD" => "Wise Cloud",
        "MANAGED" => "Wise Managed",
        _ => "Wise Network",
    };
    let quote_no = doc.quotation_number.clone().unwrap_or_default();
    let valid = quote.and_then(|q| q.due_date).map(|d| bi(&format!(" (berlaku s.d. {})", long(d)), &format!(" (valid until {})", long_en(d)))).unwrap_or_default();
    let co = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
    let summary = super::cert_docs::summary(&c.customer_code, line_name, (bi("Jenis Pesanan", "Order Type"), bi("Baru", "New")), manager.unwrap_or_default());
    let mut b: Vec<SofBlock> = Vec::new();
    let pic = [doc.field("site_pic"), doc.field("site_phone")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    b.push(SofBlock::Bar(bi("1. Para pihak", "1. Parties"), None));
    b.push(SofBlock::Table(super::cert_docs::parties(
        super::cert_docs::Party { company: co.seller_name(ent), address: super::cert_docs::head_office(&co), npwp: if ent { co.npwp.clone() } else { String::new() }, ..Default::default() },
        super::cert_docs::Party {
            name: if ent { o(&c.director_name) } else { o(&c.full_name) },
            role: if ent { o(&c.director_position) } else { String::new() },
            company: if ent { o(&c.company_name) } else { String::new() },
            address: o(&c.address).replace('\n', ", "),
            npwp: if ent { o(&c.npwp_number) } else { String::new() },
            contact: pic.clone(),
        },
    )));
    b.push(SofBlock::Bar(bi("2. Referensi", "2. References"), None));
    b.push(SofBlock::Kv(vec![(bi("Penawaran", "Quotation"), format!("{quote_no}{valid}")), (bi("Formulir", "Order form"), dash(doc.doc_number.clone().unwrap_or_default()))]));
    b.push(SofBlock::Bar(bi("3. Data layanan", "3. Service data"), None));
    b.push(SofBlock::Kv(vec![
        (bi("Layanan", "Service"), items.iter().map(|i| i.description.clone()).collect::<Vec<_>>().join(", ")),
        (bi("Lini Layanan", "Service Line"), line_name.to_string()),
        (bi("Lokasi", "Location"), if variant == "CLOUD" { "Data Center Wise Cloud".to_string() } else { dash(doc.field("install_address").replace('\n', ", ")) }),
        (bi("Kontak di Lokasi", "On-site Contact"), dash(pic)),
    ]));
    // ── 1. Penanggung jawab
    b.push(SofBlock::Bar(bi("4. Penanggung jawab", "4. Person in charge"), Some(bi("(pihak yang berwenang menandatangani · sesuai KTP)", "(authorised signatory · as per ID card)"))));
    let birth = [o(&c.director_birth_place), c.director_birth_date.map(long_bi).unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
    let mut pj = if ent {
        vec![
            (bi("NIK / No. Paspor", "ID / Passport No."), dash(o(&c.director_ktp_number))),
            (bi("Nama Lengkap", "Full Name"), dash(o(&c.director_name))),
            (bi("Tempat, Tgl Lahir", "Place, Date of Birth"), dash(birth)),
            (bi("Jabatan", "Position"), dash(o(&c.director_position))),
            (bi("Seluler", "Mobile"), dash(o(&c.director_phone))),
            ("Email".to_string(), dash(o(&c.director_email))),
        ]
    } else {
        vec![
            (bi("NIK / No. Paspor", "ID / Passport No."), dash(o(&c.ktp_number))),
            (bi("Nama Lengkap", "Full Name"), dash(o(&c.full_name))),
            (bi("Seluler", "Mobile"), dash(o(&c.phone))),
            ("Email".to_string(), c.verified_email.clone()),
        ]
    };
    b.push(SofBlock::Kv(std::mem::take(&mut pj)));
    if ent && !o(&c.director_ktp_address).is_empty() {
        b.push(SofBlock::Wide(vec![(bi("Alamat sesuai KTP", "ID Card Address"), o(&c.director_ktp_address).replace('\n', ", "))]));
    }
    // ── 2. Informasi perusahaan
    if ent {
        b.push(SofBlock::Bar(bi("5. Informasi perusahaan", "5. Company information"), None));
        b.push(SofBlock::Kv(vec![
            (bi("Nama Perusahaan", "Company Name"), dash(o(&c.company_name))),
            ("NPWP".into(), dash(o(&c.npwp_number))),
            (bi("Alamat", "Address"), dash(o(&c.address).replace('\n', ", "))),
            ("NIB".into(), dash(o(&c.nib_number))),
            (bi("Kota", "City"), dash(o(&c.city))),
            (bi("Provinsi", "Province"), dash(o(&c.province))),
            (bi("Kode Pos", "Postal Code"), dash(o(&c.postal_code))),
            (bi("Telepon", "Telephone"), dash(o(&c.phone))),
            (bi("Jenis Usaha", "Business Type"), dash(o(&c.business_type))),
            (bi("Situs Web", "Website"), dash(o(&c.website))),
            (bi("Grup Perusahaan", "Company Group"), dash(o(&c.company_group))),
            (bi("Tingkat Organisasi", "Organisation Level"), dash(o(&c.org_level))),
        ]));
        if variant != "MANAGED" {
            let deed = |no: &Option<String>, d: Option<NaiveDate>, n: &Option<String>| {
                let mut parts = Vec::new();
                if let Some(no) = no.clone().filter(|s| !s.is_empty()) {
                    parts.push(format!("No. {no}"));
                }
                if let Some(d) = d {
                    parts.push(long_bi(d));
                }
                if let Some(n) = n.clone().filter(|s| !s.is_empty()) {
                    parts.push(format!("{} {n}", bi("Notaris", "Notary")));
                }
                dash(parts.join(" · "))
            };
            let sk = [o(&c.kemenkumham_sk), c.kemenkumham_sk_date.map(long_bi).unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            b.push(SofBlock::Wide(vec![
                (bi("Akta Pendirian", "Deed of Establishment"), deed(&c.akta_pendirian_no, c.akta_pendirian_date, &c.akta_pendirian_notary)),
                (
                    bi("Akta Perubahan Terakhir", "Latest Deed of Amendment"),
                    if c.no_akta_perubahan.unwrap_or(false) { "—".into() } else { deed(&c.akta_perubahan_no, c.akta_perubahan_date, &c.akta_perubahan_notary) },
                ),
                (bi("SK Kemenkumham", "Ministry of Law Decree"), dash(sk)),
            ]));
        }
    }
    // ── 3. Kontak pelanggan
    let n3 = if ent { 6 } else { 5 };
    b.push(SofBlock::Bar(bi(&format!("{n3}. Kontak pelanggan"), &format!("{n3}. Customer contacts")), None));
    let contacts: Vec<(String, String, String, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT contact_type::text, name, email, phone, position FROM customer_contacts WHERE customer_id = $1").bind(doc.customer_id).fetch_all(&state.db).await?;
    let groups = [("BILLING", bi("Keuangan / Penagihan", "Finance / Billing")), ("ADMIN", bi("Administrasi", "Administration")), ("LEGAL", "Legal".to_string()), ("TECHNICAL", bi("Teknis", "Technical"))];
    let present: Vec<(&String, &(String, String, String, Option<String>, Option<String>))> =
        groups.iter().filter_map(|(k, label)| contacts.iter().find(|c| c.0 == *k).map(|c| (label, c))).collect();
    for pair in present.chunks(2) {
        b.push(SofBlock::Sub2(pair[0].0.to_string(), pair.get(1).map(|p| p.0.to_string()).unwrap_or_default()));
        let rows = |c: &(String, String, String, Option<String>, Option<String>)| {
            vec![(bi("Nama", "Name"), c.1.clone()), (bi("Jabatan", "Position"), dash(o(&c.4))), (bi("Seluler", "Mobile"), dash(o(&c.3))), ("Email".to_string(), c.2.clone())]
        };
        let a = rows(pair[0].1);
        let bb = pair.get(1).map(|p| rows(p.1));
        let mut kv = Vec::new();
        for (i, r) in a.into_iter().enumerate() {
            kv.push(r);
            kv.push(bb.as_ref().map(|x| x[i].clone()).unwrap_or_else(|| (String::new(), String::new())));
        }
        b.push(SofBlock::Kv(kv));
    }
    if !o(&c.billing_address).is_empty() {
        b.push(SofBlock::Wide(vec![(bi("Alamat Penagihan", "Billing Address"), o(&c.billing_address).replace('\n', ", "))]));
    }
    // ── 4. Kelengkapan dokumen
    let docs: Vec<String> = sqlx::query_scalar("SELECT doc_type::text FROM legal_documents WHERE customer_id = $1 AND status <> 'REJECTED'").bind(doc.customer_id).fetch_all(&state.db).await?;
    let has = |k: &str| docs.iter().any(|d| d == k);
    let n4 = n3 + 1;
    let (title4, checks) = if variant == "MANAGED" && !ent {
        (bi("(diunggah melalui sistem)", "(uploaded through the system)"), vec![("KTP".to_string(), has("KTP"))])
    } else if variant == "MANAGED" {
        (
            bi("(diunggah melalui sistem)", "(uploaded through the system)"),
            vec![
                (bi("KTP penanggung jawab", "ID card of signatory"), has("KTP_DIRECTOR") || has("KTP")),
                (bi("NPWP perusahaan", "Company tax ID (NPWP)"), has("NPWP")),
                (bi("NIB (opsional)", "Business ID, NIB (optional)"), has("NIB")),
                (bi("Surat Pesanan / PO (opsional)", "Purchase Order (optional)"), has("AUTHORIZATION_LETTER")),
            ],
        )
    } else if ent {
        (
            bi("(diunggah saat pendaftaran akun)", "(uploaded at account registration)"),
            vec![
                (bi("KTP penanggung jawab", "ID card of signatory"), has("KTP_DIRECTOR")),
                (bi("NPWP perusahaan", "Company tax ID (NPWP)"), has("NPWP")),
                (bi("Akta pendirian", "Deed of establishment"), has("AKTA")),
                (bi("Akta perubahan terakhir", "Latest deed of amendment"), has("AKTA") && !c.no_akta_perubahan.unwrap_or(false)),
                (bi("SK Kemenkumham", "Ministry of Law Decree"), has("SK_KEMENKUMHAM")),
                ("NIB".to_string(), has("NIB")),
            ],
        )
    } else {
        (bi("(diunggah saat pendaftaran akun)", "(uploaded at account registration)"), vec![("KTP".to_string(), has("KTP"))])
    };
    b.push(SofBlock::Bar(bi(&format!("{n4}. Kelengkapan dokumen"), &format!("{n4}. Supporting documents")), Some(title4)));
    b.push(SofBlock::Checks(checks));
    b.push(SofBlock::PageBreak);
    // ── 5. Biaya layanan
    let mut n = n4 + 1;
    let prod: Vec<(Option<String>, Option<String>)> = match doc.quotation_id {
        Some(q) => sqlx::query_as(
            "SELECT p.code, NULLIF(p.description, '') FROM billing_items i
             LEFT JOIN LATERAL (SELECT code, description FROM products WHERE lower(name) = lower(i.description) ORDER BY is_active DESC LIMIT 1) p ON true
             WHERE i.document_id = $1 ORDER BY i.sort_order",
        )
        .bind(q)
        .fetch_all(&state.db)
        .await?,
        None => Vec::new(),
    };
    let fee_rows = |mrc: bool| -> Vec<(String, String, String, i64)> {
        items
            .iter()
            .enumerate()
            .filter(|(_, i)| (i.line_kind == "MRC") == mrc)
            .map(|(k, i)| {
                let (sku, desc) = prod.get(k).cloned().unwrap_or((None, None));
                let sku = sku.unwrap_or_else(|| if mrc { "MRC".into() } else { "OTC".into() });
                (i.description.clone(), format!("{sku} · {} × {}", i.quantity.normalize(), money(i.unit_price)), desc.unwrap_or_default(), i.amount)
            })
            .collect()
    };
    let otc_rows = fee_rows(false);
    let mrc_rows = fee_rows(true);
    let otc: i64 = otc_rows.iter().map(|r| r.3).sum();
    let mrc: i64 = mrc_rows.iter().map(|r| r.3).sum();
    b.push(SofBlock::Bar(bi(&format!("{n}. Biaya layanan"), &format!("{n}. Service fees")), None));
    if project {
        b.push(SofBlock::Sub(bi("Biaya Proyek (Sekali Bayar)", "Project Fee (One-time)"), Some(bi("tanpa biaya bulanan", "no monthly fee"))));
        b.push(SofBlock::Fees(otc_rows, bi("Subtotal proyek", "Project subtotal"), otc));
    } else if variant == "MANAGED" {
        b.push(SofBlock::Sub(bi("Jasa Berlangganan (Bulanan)", "Subscription Services (Monthly)"), Some(bi("prabayar setiap bulan, tanpa masa kontrak", "prepaid monthly, no contract term"))));
        b.push(SofBlock::Fees(mrc_rows, bi("Subtotal per bulan", "Monthly subtotal"), mrc));
    } else {
        if otc > 0 {
            let hint = if variant == "CLOUD" { bi("ditagih satu kali di tagihan pertama", "billed once on the first invoice") } else { bi("dibayar di awal, sebelum instalasi dimulai", "paid up front, before installation starts") };
            b.push(SofBlock::Sub(bi("A. Biaya Sekali Bayar (OTC)", "A. One-time Fees (OTC)"), Some(hint)));
            b.push(SofBlock::Fees(otc_rows, bi("Subtotal sekali bayar", "One-time subtotal"), otc));
        }
        b.push(SofBlock::Sub(bi(&format!("{}. Biaya Bulanan", if otc > 0 { "B" } else { "A" }), &format!("{}. Monthly Fees", if otc > 0 { "B" } else { "A" })), Some(bi("dibayar rutin selama masa kontrak", "paid regularly for the contract term"))));
        b.push(SofBlock::Fees(mrc_rows, bi("Subtotal per bulan", "Monthly subtotal"), mrc));
    }
    // ── Biaya lainnya (Cloud · colocation)
    let colo = variant == "CLOUD" && items.iter().any(|i| i.description.to_lowercase().contains("colocation"));
    if colo {
        n += 1;
        b.push(SofBlock::Bar(bi(&format!("{n}. Biaya lainnya"), &format!("{n}. Other fees")), None));
        b.push(SofBlock::Wide(vec![(bi("Kelebihan listrik", "Excess power"), if ent { bi("Rp 700.000 per kelipatan 1 A di atas 220 W (1 A) per perangkat, belum termasuk PPN", "Rp 700,000 per additional 1 A above 220 W (1 A) per device, excluding VAT") } else { bi("Rp 700.000 per kelipatan 1 A di atas 220 W (1 A) per perangkat", "Rp 700,000 per additional 1 A above 220 W (1 A) per device") })]));
        let power = bi("Setiap perangkat colocation mendapat daya sebesar 220 W (1 A). Pemakaian di atas daya tersebut dikenakan biaya sebesar Rp 700.000 (tujuh ratus ribu rupiah) per kelipatan 1 A (belum termasuk PPN), berdasarkan pemakaian tertinggi (peak usage) setiap bulan yang tercatat di data center. Biaya kelebihan listrik ditagihkan melalui faktur tagihan terpisah setiap 3 bulan, terbit tanggal 1 bersamaan dengan tagihan periode berikutnya.", "Each colocation device is allotted 220 W (1 A) of power. Usage above that allotment is charged at Rp 700,000 (seven hundred thousand rupiah) per additional 1 A (excluding VAT), based on the monthly peak usage recorded by the data center. Excess power is billed on a separate invoice every 3 months, issued on the 1st together with the invoice for the following period.");
        b.push(SofBlock::Note(if ent { power } else { power.replace(" (belum termasuk PPN)", "").replace(" (excluding VAT)", "") }, false));
        b.push(SofBlock::PageBreak);
    }
    // ── Penagihan
    let no_vat = !ent;
    let bill = |rows: Vec<(String, i64)>| -> (Vec<(String, i64)>, i64) {
        let base: i64 = rows.iter().map(|r| r.1).sum();
        let mut out = rows;
        let mut total = base;
        if !no_vat {
            let t = calc::compute_totals(&[Line { description: String::new(), quantity: Decimal::ONE, unit_price: base }], true);
            out.push(("DPP (11/12)".into(), t.dpp));
            out.push(("PPN 12%".into(), t.vat));
            total = base + t.vat;
        }
        if ent && total >= calc::STAMP_RECEIPT_THRESHOLD {
            out.push((bi("Bea meterai", "Stamp duty"), calc::STAMP_DUTY));
            total += calc::STAMP_DUTY;
        }
        (out, total)
    };
    n += 1;
    b.push(SofBlock::Bar(bi(&format!("{n}. Penagihan"), &format!("{n}. Billing")), None));
    let due = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?.due_days(doc.service_line.as_deref());
    let stamp_note = if !ent { "" } else { "Bea meterai sebesar Rp 10.000 (sepuluh ribu rupiah) dikenakan jika total tagihan (termasuk PPN) sebesar Rp 10.000.000 (sepuluh juta rupiah) atau lebih." };
    let stamp_note_en = if !ent { "" } else { "Stamp duty of Rp 10,000 (ten thousand rupiah) applies when the invoice total (including VAT) is Rp 10,000,000 (ten million rupiah) or more." };
    match variant {
        "CLOUD" => {
            let mut first = Vec::new();
            if otc > 0 {
                first.push((bi("Biaya sekali bayar", "One-time fee"), otc));
            }
            first.push((bi("Biaya bulan pertama", "First month fee"), mrc));
            let (r1, t1) = bill(first);
            let (r2, t2) = bill(vec![(bi("Biaya 1 bulan", "1 month fee"), mrc)]);
            b.push(SofBlock::Boxes(vec![
                BillBox { title: bi("Tagihan Pertama (Simulasi)", "First Invoice (Simulation)"), hint: bi("Terbit tanggal 1 setelah layanan aktif (SAC)", "Issued on the 1st after activation (SAC)"), rows: r1, total: t1 },
                BillBox { title: bi("Tagihan Berikutnya", "Subsequent Invoices"), hint: bi("Terbit tanggal 1 di awal setiap periode", "Issued on the 1st of each period"), rows: r2, total: t2 },
            ]));
            b.push(SofBlock::Sub(bi("Cara Penagihan", "Billing Cycle"), Some(bi("contoh layanan aktif 15 Des", "example: active on 15 Dec"))));
            b.push(SofBlock::Steps(vec![
                (bi("15 Des · Layanan aktif", "15 Dec · Service active"), bi("SAC ditandatangani, perhitungan biaya dimulai.", "SAC signed, charges start.")),
                (bi("1 Jan · Tagihan pertama", "1 Jan · First invoice"), bi("Biaya sekali bayar + prorata 15–31 Des + periode berikutnya.", "One-time fee + pro-rata 15–31 Dec + next period.")),
                (bi("1 Feb · Tagihan kedua", "1 Feb · Second invoice"), bi("Periode berikutnya, ditambah faktur tagihan terpisah kelebihan listrik (jika ada).", "Next period, plus a separate excess power invoice (if any).")),
                (bi("Dan seterusnya", "And so on"), bi("Berulang setiap periode selama masa kontrak.", "Repeats each period for the contract term.")),
            ]));
            b.push(SofBlock::Note(bi(&format!("Catatan: jika layanan aktif tepat tanggal 1, tagihan pertama terbit di hari yang sama tanpa prorata. Setiap tagihan jatuh tempo {due} hari sejak terbit. {stamp_note} Angka di atas adalah simulasi; jumlah pasti tercantum di faktur tagihan."), &format!("Note: if the service starts exactly on the 1st, the first invoice is issued the same day with no pro-rata. Each invoice is due {due} days after issue. {stamp_note_en} The figures above are a simulation; exact amounts are stated on the invoice.")), true));
        }
        "MANAGED" if project => {
            // Proyek: tidak ada tagihan bulanan; nilai proyek dibayar sesuai termin.
            let staged = doc.field("otc_terms") == "STAGED";
            let (r1, t1) = bill(vec![(bi("Nilai proyek", "Project value"), otc)]);
            b.push(SofBlock::Boxes(vec![BillBox {
                title: if staged { bi("Tagihan Proyek (Termin)", "Project Invoice (Instalments)") } else { bi("Tagihan Proyek (Lunas)", "Project Invoice (Paid in Full)") },
                hint: if staged { bi("50% setelah SOF · 30% setelah SPK terbit · 20% setelah SHC", "50% after SOF · 30% when the work order is issued · 20% after SHC") } else { bi("Terbit setelah formulir ini ditandatangani", "Issued after this form is signed") },
                rows: r1,
                total: t1,
            }]));
            b.push(SofBlock::Note(bi(&format!("Catatan: pekerjaan dimulai setelah tagihan{} lunas dan MSA ditandatangani. Setiap tagihan jatuh tempo {due} hari sejak terbit. {stamp_note}", if staged { " termin 1" } else { "" }), &format!("Note: work starts after the {}invoice is paid and the MSA is signed. Each invoice is due {due} days after issue. {stamp_note_en}", if staged { "first " } else { "" })), true));
        }
        "MANAGED" => {
            let half = mrc * 17 / 31;
            let (r1, t1) = bill(vec![(bi("Prorata 15–31", "Pro-rata 15–31"), half), (bi("Periode bulan berikutnya", "Next month's period"), mrc)]);
            let (r2, t2) = bill(vec![(bi("Biaya jasa 1 bulan", "1 month service fee"), mrc)]);
            b.push(SofBlock::Boxes(vec![
                BillBox { title: bi("Tagihan Pertama (Simulasi)", "First Invoice (Simulation)"), hint: bi("Terbit tanggal 1 bulan berikutnya · mulai pengelolaan tanggal 15", "Issued on the 1st of the next month · management starts on the 15th"), rows: r1, total: t1 },
                BillBox { title: bi("Tagihan Kedua dan Seterusnya", "Second and Subsequent Invoices"), hint: bi("Terbit tanggal 1 setiap bulan · bulan berjalan", "Issued on the 1st of each month · current month"), rows: r2, total: t2 },
            ]));
            b.push(SofBlock::Sub(bi("Cara Penagihan", "Billing Cycle"), None));
            b.push(SofBlock::Steps(vec![
                (bi("Formulir ditandatangani", "Form signed"), bi("Data dan akses perangkat diserahkan.", "Device data and access handed over.")),
                (bi("15 Jan · SPK", "15 Jan · Work order"), bi("Pengelolaan dimulai sesuai SPK.", "Management starts per the work order.")),
                (bi("1 Feb · tagihan pertama", "1 Feb · first invoice"), bi("Prorata 15–31 Jan + Februari.", "Pro-rata 15–31 Jan + February.")),
                (bi("1 Mar · dan seterusnya", "1 Mar · and so on"), bi("Bulan berjalan saja.", "Current month only.")),
            ]));
            b.push(SofBlock::Note(bi(&format!("Catatan: mulai tepat tanggal 1 berarti tanpa prorata. Jatuh tempo {due} hari; tagihan belum dibayar 1 bulan dapat mengakibatkan penangguhan layanan. Angka di atas simulasi; jumlah pasti tercantum di faktur tagihan."), &format!("Note: starting exactly on the 1st means no pro-rata. Due in {due} days; an invoice unpaid for 1 month may result in suspension of the service. The figures above are a simulation; exact amounts are stated on the invoice.")), true));
        }
        _ if partnership => {
            let staged = doc.field("otc_terms") == "STAGED";
            let mut boxes = Vec::new();
            if otc > 0 {
                let (r1, t1) = bill(vec![(bi("Biaya sekali bayar", "One-time fee"), otc)]);
                boxes.push(BillBox {
                    title: if staged { bi("Tagihan Instalasi (Termin)", "Installation Invoice (Instalments)") } else { bi("Tagihan Instalasi (Lunas)", "Installation Invoice (Paid in Full)") },
                    hint: if staged { bi("50% setelah SOF · 30% setelah SPK internal · 20% setelah SAC", "50% after SOF · 30% after the internal work order · 20% after SAC") } else { bi("Terbit setelah formulir ini ditandatangani", "Issued after this form is signed") },
                    rows: r1,
                    total: t1,
                });
            }
            // Biaya bulanan Internet Partnership tanpa PPN.
            let (mut r2, mut t2) = (vec![(bi("Biaya 1 bulan", "1 month fee"), mrc)], mrc);
            if ent && mrc >= calc::STAMP_RECEIPT_THRESHOLD {
                r2.push((bi("Bea meterai", "Stamp duty"), calc::STAMP_DUTY));
                t2 += calc::STAMP_DUTY;
            }
            boxes.push(BillBox { title: bi("Tagihan Bulanan (Simulasi)", "Monthly Invoice (Simulation)"), hint: bi("Mulai setelah SPK Internet Partnership ditandatangani", "Starts once the Internet Partnership work order is signed"), rows: r2, total: t2 });
            b.push(SofBlock::Boxes(boxes));
            b.push(SofBlock::Note(bi(&format!("Catatan: tanpa masa uji coba. Penagihan bulanan dimulai sejak SPK Internet Partnership ditandatangani. Setiap tagihan jatuh tempo {due} hari sejak terbit. {stamp_note}"), &format!("Note: there is no trial period. Monthly billing starts once the Internet Partnership work order is signed. Each invoice is due {due} days after issue. {stamp_note_en}")), true));
        }
        _ => {
            let staged = doc.field("otc_terms") == "STAGED";
            let dp70 = doc.field("otc_terms") == "DP70";
            let mut boxes = Vec::new();
            if otc > 0 {
                let (r1, t1) = bill(vec![(bi("Biaya sekali bayar", "One-time fee"), otc)]);
                boxes.push(BillBox {
                    title: if staged || dp70 { bi("Tagihan Instalasi (Termin)", "Installation Invoice (Instalments)") } else { bi("Tagihan Instalasi (Dibayar di Awal)", "Installation Invoice (Paid Up Front)") },
                    hint: if staged { bi("50% sebelum instalasi · 30% setelah SAC · 20% setelah SHC", "50% before installation · 30% after SAC · 20% after SHC") } else if dp70 { bi("70% sebelum instalasi · 30% setelah SHC", "70% before installation · 30% after SHC") } else { bi("Terbit setelah formulir ini ditandatangani", "Issued after this form is signed") },
                    rows: r1,
                    total: t1,
                });
            }
            let (r2, t2) = bill(vec![(bi("Biaya 1 bulan", "1 month fee"), mrc)]);
            boxes.push(BillBox { title: bi("Tagihan Bulanan (Simulasi)", "Monthly Invoice (Simulation)"), hint: bi("Terbit tanggal 1 setiap bulan setelah SHC", "Issued on the 1st of each month after SHC"), rows: r2, total: t2 });
            b.push(SofBlock::Boxes(boxes));
            b.push(SofBlock::Sub(bi("Cara Penagihan", "Billing Cycle"), Some(bi("contoh SHC tanggal 15 Des", "example: SHC on 15 Dec"))));
            b.push(SofBlock::Steps(vec![
                (bi("Formulir ditandatangani", "Form signed"), if staged { bi("Tagihan termin 1 (50%) terbit. Instalasi dimulai setelah pembayaran diterima.", "Instalment 1 (50%) invoiced. Installation starts after payment is received.") } else if dp70 { bi("Tagihan DP (70%) terbit. Instalasi dimulai setelah pembayaran diterima.", "The 70% down payment is invoiced. Installation starts after payment is received.") } else { bi("Tagihan instalasi terbit. Instalasi dimulai setelah pembayaran diterima.", "Installation invoiced. Installation starts after payment is received.") }),
                (bi("Instalasi selesai · SAC", "Installation done · SAC"), bi("SAC ditandatangani, dilanjutkan uji coba 7 hari tanpa biaya.", "SAC signed, followed by a free 7-day trial.")),
                (bi("15 Des · SHC", "15 Dec · SHC"), bi("Uji coba selesai dan layanan sesuai; SHC ditandatangani, perhitungan biaya dimulai.", "Trial complete and service as specified; SHC signed, charges start.")),
                (bi("1 Jan · dan seterusnya", "1 Jan · and so on"), bi("Tagihan pertama: prorata 15–31 Des + periode 1–31 Jan. Berikutnya setiap tanggal 1.", "First invoice: pro-rata 15–31 Dec + period 1–31 Jan. Then on every 1st.")),
            ]));
            b.push(SofBlock::Note(bi(
                &format!("Catatan: instalasi dikerjakan setelah tagihan instalasi{} lunas. Masa uji coba berlaku untuk sambungan baru dan tidak ditagihkan. Masa kontrak dan penagihan dimulai sejak SHC; jika SHC ditandatangani tepat tanggal 1, tagihan pertama terbit di hari yang sama tanpa prorata. Setiap tagihan jatuh tempo {due} hari sejak terbit. {stamp_note} Angka di atas adalah simulasi; jumlah pasti tercantum di faktur tagihan.", if staged { " termin 1" } else if dp70 { " DP" } else { "" }),
                &format!("Note: installation is carried out after the {}installation invoice is paid. The trial applies to new connections and is not billed. The contract term and billing start from the SHC; if the SHC is signed exactly on the 1st, the first invoice is issued the same day with no pro-rata. Each invoice is due {due} days after issue. {stamp_note_en} The figures above are a simulation; exact amounts are stated on the invoice.", if staged { "first " } else { "" }),
            ), true));
        }
    }
    // ── Pembayaran (Managed: sebelum rincian layanan)
    let company = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
    let pay_lines = company.payment_lines(ent);
    let mut payment = vec![
        (bi("Metode Pembayaran", "Payment Method"), bi("Transfer bank, hanya ke rekening resmi. Kami tidak bertanggung jawab atas pembayaran ke rekening lain.", "Bank transfer, to the official account only. We are not liable for payments to any other account.")),
        (bi("Rekening Resmi", "Official Account"), if pay_lines.is_empty() { "[BANK] [NOMOR REKENING]".into() } else { pay_lines.join("\n") }),
        ("NPWP".to_string(), dash(company.npwp.clone())),
        (bi("Jatuh Tempo", "Due Date"), bi(&format!("{due} hari sejak faktur tagihan terbit"), &format!("{due} days after the invoice is issued"))),
        (bi("Biaya Transfer", "Transfer Fee"), bi("Ditanggung pelanggan", "Borne by the customer")),
        (bi("Berita Transfer", "Transfer Remarks"), if ent { bi("Nomor faktur tagihan dan nama perusahaan", "Invoice number and company name") } else { bi("Nomor faktur tagihan dan nama pelanggan", "Invoice number and customer name") }),
        (bi("Konfirmasi", "Confirmation"), bi(&format!("Unggah bukti transfer di sistem atau kirim ke {}", company.finance_email()), &format!("Upload proof of transfer in the system or send it to {}", company.finance_email()))),
        (bi("Faktur Tagihan", "Invoice"), bi(&format!("Dikirim dari {} ke kontak Keuangan dan tersedia di sistem", company.email_billing), &format!("Sent from {} to the Finance contact and available in the system", company.email_billing))),
        (bi("Kuitansi & Faktur Pajak", "Receipt & Tax Invoice"), bi(&format!("Terbit setelah lunas, dikirim dari {}", company.finance_email()), &format!("Issued after payment, sent from {}", company.finance_email()))),
        (bi("Keterlambatan", "Late Payment"), bi("Dapat mengakibatkan penangguhan layanan sesuai S&K", "May result in suspension of service per the Terms")),
    ];
    // Perorangan: tanpa NPWP dan faktur pajak.
    if !ent {
        let (npwp, tax) = ("NPWP".to_string(), bi("Kuitansi & Faktur Pajak", "Receipt & Tax Invoice"));
        payment.retain(|(k, _)| *k != npwp);
        for row in payment.iter_mut().filter(|(k, _)| *k == tax) {
            row.0 = bi("Kuitansi", "Receipt");
        }
    }
    if subscription {
        n += 1;
        b.push(SofBlock::Bar(bi(&format!("{n}. Pembayaran"), &format!("{n}. Payment")), None));
        b.push(SofBlock::Kv(payment.clone()));
    }
    // Kanvas Cloud dengan colocation: Penagihan dan Rincian Layanan satu halaman.
    if !colo && variant != "CLOUD" {
        b.push(SofBlock::PageBreak);
    }
    // ── Rincian layanan
    let start = NaiveDate::parse_from_str(&doc.field("install_date"), "%Y-%m-%d").ok();
    let est = start.map(|d| format!("{} – {}", long_bi(d), long_bi(d + Duration::days(18)))).unwrap_or_else(|| bi("Sesuai jadwal yang disepakati", "Per the agreed schedule"));
    n += 1;
    b.push(SofBlock::Bar(bi(&format!("{n}. Rincian layanan"), &format!("{n}. Service details")), None));
    let sla = sla_for(doc.service_line.as_deref(), variant == "TRANSIT", &doc.field("sla")).unwrap_or_default();
    let term: i64 = doc.field("contract_months").parse().unwrap_or(12);
    let sla_text = bi(&format!("Ketersediaan {sla}% per bulan, di luar pemeliharaan terjadwal"), &format!("{}% availability per month, excluding scheduled maintenance", sla.replace(',', ".")));
    let sk_ref = bi(&format!("Mengikuti S&K pada penawaran No. {quote_no}"), &format!("Per the Terms in quotation No. {quote_no}"));
    b.push(SofBlock::Wide(match variant {
        "CLOUD" => vec![
            (bi("Estimasi Mulai", "Estimated Start"), est.clone()),
            (bi("Lokasi Layanan", "Service Location"), "Data Center Wise Cloud".to_string()),
            (bi("Penempatan Rak", "Rack Placement"), bi("Ditentukan saat instalasi dan dicantumkan di SAC", "Set at installation and recorded in the SAC")),
            (bi("Akses Data Center", "Data Center Access"), bi("Hanya orang yang terdaftar di sistem", "Only people registered in the system")),
            (bi("Masa Kontrak", "Contract Term"), bi(&format!("{term} bulan sejak SAC, diperpanjang otomatis setiap {term} bulan"), &format!("{term} months from SAC, renewed automatically every {term} months"))),
            ("SLA".into(), sla_text.clone()),
            (bi("Syarat & Ketentuan", "Terms & Conditions"), sk_ref.clone()),
        ],
        "MANAGED" if project => vec![
            (bi("Estimasi Mulai", "Estimated Start"), est.clone()),
            (bi("Lingkup Pekerjaan", "Scope of Work"), items.iter().map(|i| i.description.clone()).collect::<Vec<_>>().join(", ")),
            (bi("Pelaksanaan", "Execution"), bi("Sesuai SPK, setelah MSA ditandatangani", "Per the work order, after the MSA is signed")),
            (bi("Serah Terima", "Handover"), bi("SHC ditandatangani setelah pekerjaan selesai", "SHC signed once the work is complete")),
            (bi("Syarat & Ketentuan", "Terms & Conditions"), sk_ref.clone()),
        ],
        _ if partnership => vec![
            (bi("Estimasi Mulai", "Estimated Start"), est.clone()),
            (bi("Waktu Instalasi", "Installation Time"), bi("1–30 hari kerja, paling lambat 60 hari kerja, sejak instalasi dibayar", "1–30 working days, at most 60 working days, after installation is paid")),
            (bi("Aktivasi", "Activation"), bi("Dicatat dalam SAC, dilanjutkan SPK Internet Partnership", "Recorded in the SAC, followed by the Internet Partnership work order")),
            (bi("Masa Kerja Sama", "Partnership Term"), bi(&format!("{term} bulan sejak SPK Internet Partnership, diperpanjang berdasarkan evaluasi"), &format!("{term} months from the Internet Partnership work order, renewed after evaluation"))),
            ("SLA".into(), sla_text.clone()),
            (bi("Syarat & Ketentuan", "Terms & Conditions"), sk_ref.clone()),
        ],
        "MANAGED" => vec![
            (bi("Masa Layanan", "Service Term"), bi("Bulanan, tanpa masa kontrak", "Monthly, no contract term")),
            (bi("Jam Layanan NOC", "NOC Service Hours"), bi("24 jam × 7 hari", "24 hours × 7 days")),
            (bi("Mulai Pengelolaan", "Management Start"), bi("Sesuai SPK, setelah data dan akses perangkat diterima", "Per the work order, after device data and access are received")),
            (bi("Akses", "Access"), bi("Jarak jauh dan ke lokasi, disediakan pelanggan", "Remote and on-site, provided by the customer")),
            (bi("Lingkup Pengelolaan", "Management Scope"), bi("Pemantauan, pembaruan firmware, pemeliharaan berkala, dan penanganan gangguan untuk perangkat yang dikelola.", "Monitoring, firmware updates, periodic maintenance and fault handling for the managed devices.")),
            (bi("Syarat & Ketentuan", "Terms & Conditions"), bi(&format!("Penawaran No. {quote_no} dan Ketentuan Layanan pada poin {}", n + 1), &format!("Quotation No. {quote_no} and the Service Terms in section {}", n + 1))),
        ],
        "TRANSIT" => vec![
            (bi("Estimasi Mulai", "Estimated Start"), est.clone()),
            (bi("Waktu Instalasi", "Installation Time"), bi("Paling lambat 30 hari kerja sejak instalasi dibayar dan data BGP lengkap", "At most 30 working days after installation is paid and BGP data is complete")),
            (bi("Uji Coba", "Trial"), bi("7 hari sejak SAC, tanpa biaya", "7 days from SAC, free of charge")),
            (bi("Serah Terima", "Handover"), bi("SHC ditandatangani setelah uji coba selesai dan layanan sesuai", "SHC signed after the trial ends and the service is as specified")),
            (bi("Masa Kontrak", "Contract Term"), bi(&format!("{term} bulan sejak SHC, diperpanjang otomatis setiap {term} bulan"), &format!("{term} months from SHC, renewed automatically every {term} months"))),
            ("SLA".into(), sla_text.clone()),
            (bi("Syarat & Ketentuan", "Terms & Conditions"), sk_ref.clone()),
        ],
        _ => vec![
            (bi("Estimasi Mulai", "Estimated Start"), est.clone()),
            (bi("Waktu Instalasi", "Installation Time"), bi("1–30 hari kerja, paling lambat 60 hari kerja, sejak instalasi dibayar", "1–30 working days, at most 60 working days, after installation is paid")),
            (bi("Uji Coba", "Trial"), bi("7 hari sejak SAC, tanpa biaya", "7 days from SAC, free of charge")),
            (bi("Serah Terima", "Handover"), bi("SHC ditandatangani setelah uji coba selesai dan layanan sesuai", "SHC signed after the trial ends and the service is as specified")),
            (bi("Masa Kontrak", "Contract Term"), bi(&format!("{term} bulan sejak SHC, diperpanjang otomatis setiap {term} bulan"), &format!("{term} months from SHC, renewed automatically every {term} months"))),
            ("SLA".into(), sla_text.clone()),
            (bi("Syarat & Ketentuan", "Terms & Conditions"), sk_ref.clone()),
        ],
    }));
    if variant == "CLOUD" && !doc.field("site_pic").is_empty() {
        let contact = [doc.field("site_pic"), doc.field("site_phone")].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" · ");
        let devices = doc.field("device_list");
        let mut rows = Vec::new();
        if devices.is_empty() {
            rows.push((bi("Kontak Teknis", "Technical Contact"), contact));
        } else {
            rows.push((bi("Pembawa Perangkat / Teknisi", "Device Courier / Technician"), contact));
            rows.push((bi("Daftar Perangkat (Merek/Tipe, SN, Ukuran U)", "Device List (Brand/Model, S/N, U Size)"), devices));
        }
        b.push(SofBlock::Wide(rows));
    }
    // ── Informasi teknis & titik terminasi (Wise Network)
    if network {
        let transit = variant == "TRANSIT";
        let peering_asn = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?.peering_asn;
        let sac = || bi("Dicantumkan di SAC", "Recorded in the SAC");
        let f = |k: &str| doc.field(k);
        let or = |k: &str, d: String| if f(k).is_empty() { d } else { f(k) };
        let mrc_name = items.iter().find(|i| i.line_kind == "MRC").map(|i| i.description.clone()).unwrap_or_default();
        n += 1;
        b.push(SofBlock::Bar(bi(&format!("{n}. Informasi teknis"), &format!("{n}. Technical information")), None));
        b.push(SofBlock::Sub(bi("Dari Kami", "From Us"), Some(bi("ditetapkan sesuai paket", "set by the package"))));
        b.push(SofBlock::Kv(vec![
            (bi("Jenis Layanan", "Service Type"), or("tech_type", if transit { "IP Transit".into() } else { bi("Fiber Optik Internet", "Fibre Optic Internet") })),
            ("Routing".into(), or("tech_routing", if transit { "BGP".into() } else { "Static".into() })),
            (bi("Kapasitas", "Capacity"), or("tech_capacity", dash(mrc_name))),
            (bi("Media Transmisi", "Transmission Media"), or("tech_media", if transit { "Cross-connect".into() } else { bi("Serat optik", "Optical fibre") })),
            ("IP P2P".into(), or("tech_p2p", sac())),
            (if transit { bi("Antarmuka", "Interface") } else { bi("IP Publik", "Public IP") }, or(if transit { "tech_iface" } else { "tech_public" }, sac())),
            ("VLAN".into(), or("tech_vlan", sac())),
            (bi("Mode Port", "Port Mode"), or("tech_port", sac())),
        ]));
        if !transit && !f("tech_iface").is_empty() {
            b.push(SofBlock::Kv(vec![(bi("Antarmuka", "Interface"), f("tech_iface"))]));
        }
        b.push(SofBlock::Sub(bi("Kelengkapan Teknis", "Technical Details"), Some(bi("diisi pelanggan di sistem setelah terverifikasi", "filled in by the customer in the system after verification"))));
        if transit {
            b.push(SofBlock::Kv(vec![("Jumbo Frame".into(), dash(f("tech_jumbo"))), ("MTU".into(), dash(f("tech_mtu")))]));
            b.push(SofBlock::Sub(bi("Data BGP", "BGP Data"), None));
            b.push(SofBlock::Wide(vec![
                (bi("ASN Peering (Kami)", "Our Peering ASN"), dash(peering_asn.clone())),
                ("ASN".into(), dash(f("bgp_asn"))),
                ("AS-SET".into(), dash(f("bgp_asset"))),
                ("Prefix Address".into(), dash(f("bgp_prefix"))),
                ("ASN Downstream".into(), dash(f("bgp_down_asn"))),
                ("Prefix Downstream".into(), dash(f("bgp_down_prefix"))),
            ]));
            b.push(SofBlock::Note(bi("ASN, AS-SET, dan seluruh prefiks (termasuk downstream) wajib terdaftar atas nama pemiliknya di RIR/NIR (APNIC, IDNIC, atau RIPE NCC), memiliki objek route dan RPKI yang valid, serta mengikuti batas Maximum Prefix dan AS Path Length pada S&K. Penambahan prefiks diajukan terlebih dahulu untuk didaftarkan pada filter.", "The ASN, AS-SET and all prefixes (including downstream) must be registered in the owner's name with an RIR/NIR (APNIC, IDNIC or RIPE NCC), have valid route objects and RPKI, and follow the Maximum Prefix and AS Path Length limits in the Terms. New prefixes are submitted in advance to be added to the filters."), false));
        } else {
            b.push(SofBlock::Kv(vec![
                (bi("Mode IP", "IP Mode"), dash(f("tech_ip_mode"))),
                ("Jumbo Frame".into(), dash(f("tech_jumbo"))),
                ("MTU".into(), dash(f("tech_mtu"))),
                ("IPv6".into(), dash(f("tech_ipv6"))),
            ]));
            let rdns: Vec<String> = f("tech_rdns").lines().map(str::to_string).collect();
            let list = (0..5).map(|i| format!("{}. {}", i + 1, rdns.get(i).cloned().unwrap_or_else(|| "—".into()))).collect::<Vec<_>>().join("\n");
            b.push(SofBlock::Wide(vec![("Reverse DNS (PTR)".into(), list)]));
        }
        n += 1;
        b.push(SofBlock::Bar(bi(&format!("{n}. Titik terminasi"), &format!("{n}. Termination points")), None));
        if transit {
            b.push(SofBlock::Wide(vec![(bi("Titik Interkoneksi", "Interconnection Point"), or("term_ix", bi("Ditentukan saat aktivasi", "Set at activation"))), ("Port".into(), or("term_port", sac()))]));
        } else {
            b.push(SofBlock::Sub(bi("Sisi A", "Side A"), Some(bi("dari kami", "from us"))));
            b.push(SofBlock::Kv(vec![("POP".into(), or("term_pop", bi("Ditentukan saat survei, dicantumkan di SAC", "Set at the survey, recorded in the SAC"))), (bi("Jalur Kabel", "Cable Route"), or("term_path", bi("Ditentukan saat survei", "Set at the survey")))]));
            b.push(SofBlock::Sub(bi("Sisi B", "Side B"), Some(bi("lokasi pelanggan · diisi pelanggan", "customer site · filled in by the customer"))));
            b.push(SofBlock::Kv(vec![
                (bi("Nama Lokasi", "Site Name"), dash(f("site_name"))),
                (bi("Koordinat", "Coordinates"), dash(f("site_coords"))),
                (bi("Gedung / Lantai / Ruang", "Building / Floor / Room"), dash(f("site_building"))),
                (bi("Tempat Perangkat", "Device Location"), dash(f("site_device"))),
            ]));
            b.push(SofBlock::Wide(vec![(bi("Alamat", "Address"), dash(f("install_address").replace('\n', ", ")))]));
            b.push(SofBlock::Sub(bi("Kontak, Akses & Jadwal", "Contacts, Access & Schedule"), Some(bi("diisi pelanggan", "filled in by the customer"))));
            let contact = [f("site_pic"), f("site_phone")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            let sched = start.map(|d| { let at = if f("install_time").is_empty() { String::new() } else { format!(", {} WIB", f("install_time")) }; bi(&format!("Diharapkan {}{at}", long(d)), &format!("Expected {}{at}", long_en(d))) }).unwrap_or_else(|| "—".into());
            b.push(SofBlock::Kv(vec![
                (bi("Kontak di Lokasi", "On-site Contact"), dash(contact)),
                (bi("Kontak Cadangan", "Backup Contact"), dash(f("site_backup"))),
                (bi("Pengelola Gedung", "Building Management"), dash(f("site_bm"))),
                (bi("Jam Akses Lokasi", "Site Access Hours"), dash(f("site_hours"))),
                (bi("Persyaratan Gedung", "Building Requirements"), dash(f("site_rules"))),
                (bi("Jadwal Instalasi", "Installation Schedule"), sched),
            ]));
        }
    }
    let statement_common = vec![
        bi(
            &format!("Data dalam formulir ini dibuat otomatis oleh sistem sesuai data yang diinput pelanggan secara sadar pada saat registrasi. Pelanggan menyatakan bahwa seluruh data dan dokumen yang diberikan adalah benar dan sah, serta telah membaca, memahami, dan menyetujui Syarat & Ketentuan pada penawaran yang menjadi referensi formulir ini{}.", if subscription { format!(" serta Ketentuan Layanan pada poin {}", n + 1) } else { String::new() }),
            &format!("The data in this form is generated by the system from data knowingly entered by the customer at registration. The customer declares that all data and documents provided are true and valid, and has read, understood and agreed to the Terms & Conditions in the quotation this form refers to{}.", if subscription { format!(" and the Service Terms in section {}", n + 1) } else { String::new() }),
        ),
        if ent { bi("Formulir ini ditandatangani oleh penanggung jawab yang berwenang mewakili perusahaan atau oleh penerima kuasanya.", "This form is signed by a person authorised to represent the company, or by their attorney-in-fact.") } else { bi("Formulir ini ditandatangani oleh pelanggan sendiri atau oleh penerima kuasanya.", "This form is signed by the customer, or by their attorney-in-fact.") },
        bi("Formulir ini berlaku sampai dengan masa berlaku penawaran yang menjadi referensinya. Apabila sampai tanggal tersebut belum ditandatangani, formulir dinyatakan batal dan akan diterbitkan ulang.", "This form is valid for as long as the quotation it refers to. If it has not been signed by that date, it is void and will be reissued."),
    ];
    let mut statement = statement_common;
    if subscription {
        n += 1;
        b.push(SofBlock::Bar(format!("{n}. Ketentuan layanan"), None));
        b.push(SofBlock::Numbered(vec![
            bi("Biaya jasa pengelolaan dihitung per level layanan sesuai jumlah dan kompleksitas perangkat. Penambahan perangkat dalam batas kuota tidak mengubah biaya bulanan; apabila melebihi kuota, level dinaikkan sesuai penawaran baru. Penurunan level tidak dapat dilakukan selama lingkup pekerjaan dan perusahaan pelanggan masih sama.", "The management fee is set per service level according to the number and complexity of devices. Adding devices within the quota does not change the monthly fee; beyond the quota, the level is raised under a new quotation. The level cannot be lowered while the scope of work and the customer company remain the same."),
            bi("Perangkat yang dikelola wajib milik perusahaan pelanggan yang tercantum di formulir ini; perangkat milik perusahaan lain tidak dapat dimasukkan dan wajib dipesan sendiri oleh perusahaan tersebut.", "Managed devices must be owned by the customer company named in this form; devices owned by another company cannot be included and must be ordered by that company itself."),
            bi("Pekerjaan di luar lingkup pengelolaan, termasuk penggantian suku cadang di luar garansi, ditagihkan terpisah setelah disetujui pelanggan.", "Work outside the management scope, including out-of-warranty spare parts, is billed separately after the customer approves it."),
            bi("Layanan berjalan bulanan tanpa masa kontrak minimum. Permohonan berhenti diajukan paling lambat 30 hari sebelum tanggal berhenti; tagihan berjalan hingga tanggal tersebut.", "The service runs monthly with no minimum contract term. A request to stop is submitted at least 30 days before the stop date; billing continues until that date."),
        ]));
        statement.extend([
            bi("Pengelolaan dimulai berdasarkan SPK setelah data dan akses perangkat diterima. Tagihan pertama terbit tanggal 1 bulan berikutnya, berisi prorata sejak tanggal mulai dan bulan berjalan; tagihan selanjutnya berisi bulan berjalan dan terbit tanggal 1 setiap bulan.", "Management starts under a work order once device data and access are received. The first invoice is issued on the 1st of the following month, covering the pro-rata period from the start date plus the current month; later invoices cover the current month and are issued on the 1st of each month."),
            bi("Formulir ini, penawaran, dan SPK menjadi dasar layanan dan penagihan.", "This form, the quotation and the work order are the basis of the service and of billing."),
            if ent { bi(&format!("Penambahan perangkat dan perubahan level layanan mengikuti Ketentuan Layanan pada poin {n}, diajukan melalui sistem atau tim sales, dan dicatat sebagai revisi formulir ini. Perubahan data perusahaan dan kontak wajib diperbarui melalui sistem."), &format!("Added devices and service level changes follow the Service Terms in section {n}, are requested through the system or the sales team, and are recorded as a revision of this form. Changes to company and contact data must be updated through the system.")) } else { bi(&format!("Penambahan perangkat dan perubahan level layanan mengikuti Ketentuan Layanan pada poin {n}, diajukan melalui sistem atau tim sales, dan dicatat sebagai revisi formulir ini. Perubahan data dan kontak wajib diperbarui melalui sistem."), &format!("Added devices and service level changes follow the Service Terms in section {n}, are requested through the system or the sales team, and are recorded as a revision of this form. Changes to personal and contact data must be updated through the system.")) },
        ]);
    } else {
        if !project {
            b.push(SofBlock::PageBreak);
        }
        if partnership {
            let co = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
            let pct = |key: &str, fallback: &str| {
                let own = doc.field(key);
                let v = if own.trim().is_empty() { fallback.to_string() } else { own };
                if v.trim().is_empty() { bi("Belum diisi", "Not set yet") } else { format!("{}%", v.trim()) }
            };
            n += 1;
            b.push(SofBlock::Bar(bi(&format!("{n}. Setoran Internet Partnership"), &format!("{n}. Internet Partnership remittance")), Some(bi("disetor paling lambat setiap akhir bulan", "remitted by the end of each month"))));
            b.push(SofBlock::Kv(vec![("BHP".to_string(), pct("bhp_pct", &co.partner_bhp_pct)), ("USO".to_string(), pct("uso_pct", &co.partner_uso_pct))]));
        }
        n += 1;
        b.push(SofBlock::Bar(bi(&format!("{n}. Pembayaran"), &format!("{n}. Payment")), None));
        b.push(SofBlock::Kv(payment));
        if project {
            statement.extend([
                bi("Pekerjaan proyek dikerjakan berdasarkan formulir ini, MSA, dan SPK. Selesainya pekerjaan dicatat dalam SHC.", "The project is carried out under this form, the MSA and the work order. Completion is recorded in the SHC."),
            ]);
        } else if partnership {
            statement.extend([
                bi("Aktivasi dicatat dalam SAC. Setelah itu para pihak menandatangani SPK Internet Partnership; penagihan dimulai sejak SPK Internet Partnership ditandatangani.", "Activation is recorded in the SAC. The parties then sign the partnership work order; billing starts once it is signed."),
            ]);
        } else if variant == "CLOUD" {
            statement.extend([
                bi("Kami menyiapkan dan mengaktifkan layanan sesuai rincian dalam formulir ini. Aktivasi dicatat dalam Berita Acara Aktivasi (SAC); masa kontrak dan penagihan dimulai sejak SAC.", "We prepare and activate the service as detailed in this form. Activation is recorded in the Service Activation Certificate (SAC); the contract term and billing start from the SAC."),
                bi("Setelah SAC ditandatangani, para pihak menandatangani Perjanjian Kerja Sama (MSA). Selama MSA belum ditandatangani, formulir ini, penawaran, dan SAC menjadi dasar layanan dan penagihan.", "After the SAC is signed, the parties sign the Master Service Agreement (MSA). Until it is signed, this form, the quotation and the SAC are the basis of the service and of billing."),
                bi("Perangkat milik pelanggan yang ditempatkan di data center menjadi tanggung jawab pelanggan.", "Customer-owned equipment placed in the data center is the customer's responsibility."),
                bi("Perubahan layanan mengikuti Syarat & Ketentuan, diajukan melalui sistem atau tim sales, dan dicatat sebagai revisi formulir ini. Perubahan data perusahaan dan kontak wajib diperbarui melalui sistem.", "Service changes follow the Terms & Conditions, are requested through the system or the sales team, and are recorded as a revision of this form. Changes to company and contact data must be updated through the system."),
            ]);
        } else {
            statement.extend([
                bi("Kami menyiapkan dan mengaktifkan layanan sesuai rincian dalam formulir ini. Selesainya instalasi dicatat dalam Berita Acara Aktivasi (SAC), dilanjutkan uji coba 7 hari. Setelah uji coba selesai dan layanan sesuai, para pihak menandatangani Berita Acara Serah Terima (SHC); masa kontrak dan penagihan dimulai sejak SHC.", "We prepare and activate the service as detailed in this form. Completion of installation is recorded in the Service Activation Certificate (SAC), followed by a 7-day trial. Once the trial ends and the service is as specified, the parties sign the Service Handover Certificate (SHC); the contract term and billing start from the SHC."),
                bi("Setelah SHC ditandatangani, para pihak menandatangani Perjanjian Kerja Sama (MSA). Selama MSA belum ditandatangani, formulir ini, penawaran, SAC, dan SHC menjadi dasar layanan dan penagihan.", "After the SHC is signed, the parties sign the Master Service Agreement (MSA). Until it is signed, this form, the quotation, the SAC and the SHC are the basis of the service and of billing."),
                bi("Biaya instalasi yang telah dibayar tidak dapat dikembalikan. Setelah formulir ini ditandatangani, pelanggan wajib melanjutkan proses hingga layanan diterima dengan baik dan SHC ditandatangani; selama masa uji coba, kami menyelesaikan setiap kendala hingga layanan berjalan sesuai rincian formulir ini. Pemutusan setelah SHC dikenakan denda sesuai Syarat & Ketentuan.", "Installation fees already paid are not refundable. After signing this form, the customer must see the process through until the service is properly accepted and the SHC is signed; during the trial we resolve every issue until the service works as detailed in this form. Termination after the SHC is subject to a penalty under the Terms & Conditions."),
                bi("Perangkat milik pelanggan menjadi tanggung jawab pelanggan.", "Customer-owned equipment is the customer's responsibility."),
                bi("Gangguan akibat tindakan pemerintah, termasuk undang-undang, peraturan, atau perintah otoritas yang berlaku, berada di luar SLA.", "Disruption caused by government action, including laws, regulations or orders of a competent authority, is outside the SLA."),
                bi("Perubahan layanan (naik atau turun kapasitas, maupun pindah lokasi) mengikuti Syarat & Ketentuan, diajukan melalui sistem atau tim sales, dan dicatat sebagai revisi formulir ini. Perubahan data perusahaan dan kontak wajib diperbarui melalui sistem.", "Service changes (capacity upgrade or downgrade, or relocation) follow the Terms & Conditions, are requested through the system or the sales team, and are recorded as a revision of this form. Changes to company and contact data must be updated through the system."),
            ]);
        }
    }
    if !ent {
        for x in statement.iter_mut() {
            *x = x.replace("data perusahaan dan kontak", "data dan kontak").replace("company and contact data", "personal and contact data");
        }
    }
    Ok((summary, b, statement))
}
