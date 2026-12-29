//! Stage 3 — Sales: prospects, sending quotations (SPH) by email, and customer acceptance.
//!
//! Flow: a prospect (name + email + phone) gets a quotation → approval (CTO < Rp10 jt, Direktur ≥ Rp10 jt) →
//! the quotation is emailed with its PDF and a private link → the customer accepts (personal: "Agree" button;
//! enterprise: signed & stamped scan) through the link, the portal, or staff upload it on their behalf →
//! for a prospect an invitation is sent automatically → on registration the quotation moves to the new customer.

use super::billing_pdf::{build_pdf, pdf_response};
use super::shared::*;
use super::staff::{issue_invitation, local_today};
use crate::auth::{self, Client, CurrentUser, Staff};
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::render::page;
use crate::security::{self, sha256_hex, valid_email};
use crate::state::AppState;
use crate::storage::clean_name;
use crate::util::{audit, len_between, read_multipart, valid_phone, FormData};
use axum::extract::{Multipart, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Form;
use chrono::{DateTime, NaiveDate, Utc};
use minijinja::context;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Quotations below this total are approved by the CTO (manager role); from here on by the Direktur (superuser).
pub const QUOTE_DIREKTUR_THRESHOLD: i64 = 10_000_000;
/// Quotations without an explicit validity date are valid this many days.
pub const QUOTE_VALID_DAYS: i64 = 14;

/// Who may approve a billing document: the Direktur always; the CTO for quotations and invoices below Rp10 jt.
pub fn can_approve(user: &CurrentUser, doc_type: &str, total: i64) -> bool {
    user.can_doc(doc_type) && (user.is_superuser || (user.caps.approve && matches!(doc_type, "QUO" | "INV") && total < QUOTE_DIREKTUR_THRESHOLD))
}

pub fn valid_until(doc: &BillingDoc) -> NaiveDate {
    doc.due_date.unwrap_or(doc.issue_date + chrono::Duration::days(QUOTE_VALID_DAYS))
}

// ───────────── Prospects ─────────────

#[derive(Serialize, sqlx::FromRow)]
struct ProspectRow {
    id: Uuid,
    customer_type: String,
    name: String,
    email: String,
    phone: String,
    pic_name: String,
    notes: Option<String>,
    status: String,
    customer_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    quotes: i64,
    accepted: i64,
    coverage: Option<String>,
}

const PROSPECT_SELECT: &str = "SELECT p.id, p.customer_type::text AS customer_type, p.name, p.email, p.phone, p.pic_name, p.notes, p.status, p.customer_id, p.created_at,
        (SELECT count(*) FROM billing_documents d WHERE d.prospect_id = p.id AND d.status <> 'CANCELLED') AS quotes,
        (SELECT count(*) FROM billing_documents d WHERE d.prospect_id = p.id AND d.accepted_at IS NOT NULL) AS accepted,
        (SELECT k.result FROM coverage_checks k WHERE k.prospect_id = p.id ORDER BY k.created_at DESC LIMIT 1) AS coverage
     FROM prospects p";

#[derive(Deserialize)]
pub struct SalesQuery {
    tab: Option<String>,
    q: Option<String>,
}

pub async fn sales(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<SalesQuery>) -> AppResult<Response> {
    let tab = match q.tab.as_deref() {
        Some(t @ ("INVITED" | "CONVERTED" | "LOST" | "ALL")) => t.to_string(),
        _ => "OPEN".to_string(),
    };
    let search = q.q.unwrap_or_default().trim().to_lowercase();
    let scope = super::am::Scope::load(&state.db, &user).await?;
    let mut rows: Vec<ProspectRow> = sqlx::query_as(&format!("{PROSPECT_SELECT} ORDER BY p.created_at DESC LIMIT 1000")).fetch_all(&state.db).await?;
    if let Some(s) = &scope {
        rows.retain(|r| s.either(None, Some(r.id)));
    }
    let count = |s: &str| rows.iter().filter(|r| r.status == s).count();
    let counts = context! { open => count("OPEN"), invited => count("INVITED"), converted => count("CONVERTED"), lost => count("LOST"), all => rows.len() };
    let prospects: Vec<&ProspectRow> = rows
        .iter()
        .filter(|r| tab == "ALL" || r.status == tab)
        .filter(|r| search.is_empty() || format!("{} {} {}", r.name, r.email, r.phone).to_lowercase().contains(&search))
        .collect();
    // Quotations awaiting approval or the customer's answer, for the side panel.
    let mut open_quotes: Vec<BillingDoc> = sqlx::query_as(&format!(
        "{DOC_SELECT} WHERE d.doc_type = 'QUO' AND d.accepted_at IS NULL AND d.status IN ('PENDING_APPROVAL', 'APPROVED', 'SENT') ORDER BY d.created_at DESC LIMIT 50"
    ))
    .fetch_all(&state.db)
    .await?;
    let mut followups = super::collections::open_followups(&state).await?;
    if let Some(s) = &scope {
        open_quotes.retain(|d| s.either(d.customer_id, d.prospect_id));
        followups.retain(|f| s.customer(f.customer_id));
    }
    let can_assign = !user.caps.sales || user.caps.approve;
    let managers = if can_assign { super::am::sales_staff(&state.db).await? } else { Vec::new() };
    page(
        &state,
        &headers,
        Some(&user),
        "staff/sales.html",
        context! { title => "Prospects & Quotations", subtitle => "Prospects, invitations & price quotations", prospects, counts, tab, search, open_quotes, followups, can_assign, managers },
    )
    .await
}

#[derive(Deserialize)]
pub struct ProspectForm {
    customer_type: String,
    name: String,
    email: String,
    phone: String,
    #[serde(default)]
    pic_name: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    account_manager: String,
}

fn check_prospect(f: &ProspectForm, back: &str) -> AppResult<(String, String, String, Option<String>)> {
    let name = f.name.split_whitespace().collect::<Vec<_>>().join(" ");
    let email = f.email.trim().to_lowercase();
    if !matches!(f.customer_type.as_str(), "ENT" | "IND") || !len_between(&name, 2, 200) || !valid_email(&email) {
        return Err(AppError::flash(back, "Enter the type, name and a valid email."));
    }
    let key = if f.customer_type == "ENT" { "company_name" } else { "full_name" };
    crate::util::check_field("Name", key, &name).map_err(|m| AppError::flash(back, m))?;
    if !valid_phone(&f.phone) {
        return Err(AppError::flash(back, "Enter a valid phone number."));
    }
    let notes = Some(f.notes.trim().chars().take(2000).collect::<String>()).filter(|n| !n.is_empty());
    Ok((name, email, f.phone.trim().to_string(), notes))
}

pub async fn create_prospect(State(state): State<AppState>, Staff(user): Staff, Form(f): Form<ProspectForm>) -> AppResult<Response> {
    let back = "/backend/sales";
    let (name, email, phone, notes) = check_prospect(&f, back)?;
    let manager = super::am::chosen(&state.db, &user, &f.account_manager).await?;
    if super::am::taken(&state.db, manager, &f.customer_type, &name, &email, &phone).await? {
        return Err(AppError::flash(back, super::am::taken_message(&f.customer_type)));
    }
    let customer: Option<Uuid> = sqlx::query_scalar("SELECT id FROM customers WHERE verified_email = $1 UNION SELECT c.id FROM customers c JOIN users u ON u.id = c.user_id WHERE u.email = $1 LIMIT 1")
        .bind(&email)
        .fetch_optional(&state.db)
        .await?;
    if let Some(cid) = customer {
        return Err(AppError::flash(format!("/backend/customers/{cid}"), "This email already belongs to a customer: make the quotation for the customer."));
    }
    let open: Option<Uuid> = sqlx::query_scalar("SELECT id FROM prospects WHERE email = $1 AND status IN ('OPEN', 'INVITED') LIMIT 1").bind(&email).fetch_optional(&state.db).await?;
    if let Some(pid) = open {
        return Err(AppError::flash(format!("/backend/sales/prospects/{pid}"), "This email is already an open prospect."));
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO prospects (customer_type, name, email, phone, notes, created_by, pic_name, account_manager_id) VALUES ($1::customer_type, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(&f.customer_type)
    .bind(&name)
    .bind(&email)
    .bind(&phone)
    .bind(&notes)
    .bind(user.id)
    .bind(f.pic_name.trim())
    .bind(manager)
    .fetch_one(&state.db)
    .await?;
    audit(&state.db, Some(user.id), Some(&user.email), "prospect.created", "prospect", Some(id), Some(serde_json::json!({ "email": email }))).await?;
    Ok(redirect_ok(&format!("/backend/sales/prospects/{id}"), "Prospect added. Create the quotation next."))
}

pub async fn prospect(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let p: ProspectRow = sqlx::query_as(&format!("{PROSPECT_SELECT} WHERE p.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    let quotes: Vec<BillingDoc> = sqlx::query_as(&format!("{DOC_SELECT} WHERE d.prospect_id = $1 ORDER BY d.created_at DESC")).bind(id).fetch_all(&state.db).await?;
    let invitation: Option<(DateTime<Utc>, bool, bool)> = sqlx::query_as(
        "SELECT i.created_at, i.accepted_at IS NOT NULL, i.revoked_at IS NOT NULL OR i.expires_at < now() FROM prospects p JOIN client_invitations i ON i.id = p.invitation_id WHERE p.id = $1",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let title = p.name.clone();
    let am: Option<Uuid> = sqlx::query_scalar("SELECT account_manager_id FROM prospects WHERE id = $1").bind(id).fetch_one(&state.db).await?;
    let manager = super::am::name_of(&state.db, am).await?;
    let managers = if user.caps.approve { super::am::sales_staff(&state.db).await? } else { Vec::new() };
    page(
        &state,
        &headers,
        Some(&user),
        "staff/prospect.html",
        context! { title, subtitle => "Prospect", p, quotes, invitation, coverage => super::coverage::list(&state.db, Some(id), None).await?, can_check => user.caps.sales, manager, can_move => user.caps.approve, managers , interconnect_points => crate::settings::interconnect_list(&crate::settings::CompanySettings::load(&state.db, &state.cfg).await?.interconnect_points) },
    )
    .await
}

pub async fn update_prospect(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<ProspectForm>) -> AppResult<Response> {
    let back = format!("/backend/sales/prospects/{id}");
    let (name, email, phone, notes) = check_prospect(&f, &back)?;
    let holder: Option<Uuid> = sqlx::query_scalar("SELECT account_manager_id FROM prospects WHERE id = $1").bind(id).fetch_optional(&state.db).await?.flatten();
    if super::am::taken(&state.db, holder.unwrap_or(user.id), &f.customer_type, &name, &email, &phone).await? {
        return Err(AppError::flash(back, super::am::taken_message(&f.customer_type)));
    }
    let res = sqlx::query(
        "UPDATE prospects SET customer_type = $2::customer_type, name = $3, email = $4, phone = $5, notes = $6, pic_name = $7, updated_at = now() WHERE id = $1 AND status IN ('OPEN', 'LOST')",
    )
    .bind(id)
    .bind(&f.customer_type)
    .bind(&name)
    .bind(&email)
    .bind(&phone)
    .bind(&notes)
    .bind(f.pic_name.trim())
    .execute(&state.db)
    .await?;
    if res.rows_affected() != 1 {
        return Err(AppError::flash(back, "An invited or converted prospect can no longer be edited."));
    }
    audit(&state.db, Some(user.id), Some(&user.email), "prospect.updated", "prospect", Some(id), None).await?;
    Ok(redirect_ok(&back, "Prospect saved."))
}

#[derive(Deserialize)]
pub struct StatusForm {
    status: String,
}

/// Marks a prospect as lost, or reopens it.
pub async fn prospect_status(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<StatusForm>) -> AppResult<Response> {
    let back = format!("/backend/sales/prospects/{id}");
    let (to, from) = match f.status.as_str() {
        "LOST" => ("LOST", "OPEN"),
        "OPEN" => ("OPEN", "LOST"),
        _ => return Err(AppError::BadRequest("status".into())),
    };
    let res = sqlx::query("UPDATE prospects SET status = $2, updated_at = now() WHERE id = $1 AND status = $3").bind(id).bind(to).bind(from).execute(&state.db).await?;
    if res.rows_affected() != 1 {
        return Err(AppError::flash(back, "The prospect changed; refresh and try again."));
    }
    audit(&state.db, Some(user.id), Some(&user.email), "prospect.status", "prospect", Some(id), Some(serde_json::json!({ "status": to }))).await?;
    Ok(redirect_ok(&back, if to == "LOST" { "Prospect marked as cancelled." } else { "Prospect reopened." }))
}

// ───────────── Sending a quotation ─────────────

async fn load_doc(state: &AppState, id: Uuid) -> AppResult<BillingDoc> {
    sqlx::query_as(&format!("{DOC_SELECT} WHERE d.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)
}

/// The address a quotation goes to: the prospect, or the customer's billing contact (else the verified email).
pub async fn recipient_email(state: &AppState, doc: &BillingDoc) -> AppResult<Option<String>> {
    Ok(match (doc.customer_id, doc.prospect_id) {
        (Some(cid), _) => {
            sqlx::query_scalar(
                "SELECT COALESCE((SELECT email FROM customer_contacts WHERE customer_id = c.id AND contact_type = 'BILLING'), c.verified_email) FROM customers c WHERE c.id = $1",
            )
            .bind(cid)
            .fetch_optional(&state.db)
            .await?
        }
        (None, Some(pid)) => sqlx::query_scalar("SELECT email FROM prospects WHERE id = $1").bind(pid).fetch_optional(&state.db).await?,
        _ => None,
    })
}

/// Emails an approved quotation (PDF attached) with a private link to view and accept it. Sending again replaces the
/// link, so only the latest email works.
pub async fn send_quotation(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let back = format!("/backend/billing/{id}");
    let doc = load_doc(&state, id).await?;
    if doc.doc_type != "QUO" || !matches!(doc.status.as_str(), "APPROVED" | "SENT") || doc.accepted_at.is_some() {
        return Err(AppError::flash(back, "Only an approved quotation that is not yet accepted can be sent."));
    }
    let to = recipient_email(&state, &doc).await?.ok_or_else(|| AppError::flash(&back, "The recipient has no email address."))?;
    let token = security::random_hex(32);
    sqlx::query("UPDATE billing_documents SET status = 'SENT', sent_at = now(), accept_token_hash = $2 WHERE id = $1").bind(id).bind(sha256_hex(&token)).execute(&state.db).await?;
    let link = format!("{}/q/{token}", state.cfg.app_url);
    let number = doc.doc_number.clone().unwrap_or_default();
    let until = valid_until(&doc).format("%d-%m-%Y").to_string();
    let name = doc.customer_name.clone();
    let personal = doc.customer_type == "IND";
    let (route, _) = crate::settings::smtp_route(&state, Some(crate::settings::Mailbox::Sales)).await;
    let smtp_configured = route.is_some();
    let (email_sent, email_error) = if smtp_configured {
        let how_id = if personal { "klik tombol \"Setuju\"" } else { "unggah scan penawaran yang sudah ditandatangani dan dicap" };
        // Kanvas e-quo: lencana lini, ringkasan (Nomor, Layanan, Total, Berlaku Sampai), PDF, tombol Setujui di Portal.
        let _ = &until;
        let line = crate::mail::line_badge(doc.service_line.as_deref());
        let items = doc_items(&state.db, id).await?;
        let service = match items.iter().find(|i| i.line_kind == "MRC").or(items.first()) {
            Some(i) => {
                let more = items.len().saturating_sub(1);
                let q = i.quantity.normalize();
                let base = if q == rust_decimal::Decimal::ONE { i.description.clone() } else { format!("{} × {q}", i.description) };
                if more > 0 { format!("{base} (+{more} item)") } else { base }
            }
            None => "-".into(),
        };
        let badge = if line.is_empty() { String::new() } else { format!("@@ {line}\n\n") };
        let for_line = if line.is_empty() { String::new() } else { format!(" untuk layanan {line}") };
        let body = format!(
            "{badge}# Surat Penawaran Harga\n\nYth. {},\n\nTerima kasih atas minat Anda. Berikut penawaran{for_line}:\n\n\
             | Nomor: {number}\n| Layanan: {}\n| Total: {}\n| Berlaku Sampai: {}\n\n\
             [[Setujui di Portal]] {link}\n\n\
             ~ Untuk menyetujui, buka tombol di atas lalu {how_id}. Ada pertanyaan? Balas email ini dan pesan Anda langsung diterima tim sales.",
            crate::mail::one_line(&name),
            crate::mail::one_line(&service),
            crate::render::format_idr(doc.total),
            crate::mail::date_id(valid_until(&doc)),
        );
        let how_en = if personal { "click the \"Approve\" button" } else { "upload the signed and stamped quotation" };
        let for_line_en = if line.is_empty() { String::new() } else { format!(" for {line}") };
        let en = format!(
            "# Price Quotation\n\nDear {},\n\nThank you for your interest. Here is our quotation{for_line_en}:\n\n\
             | Quotation Number: {number}\n| Service: {}\n| Total: {}\n| Valid Until: {}\n\n\
             [[Approve in Portal]] {link}\n\n\
             ~ To approve, open the button above and {how_en}. Any questions? Reply to this email and our sales team will receive it.",
            crate::mail::one_line(&name),
            crate::mail::one_line(&service),
            crate::render::format_idr(doc.total),
            crate::mail::date_en(valid_until(&doc)),
        );
        let body = crate::mail::bilingual(&body, &en);
        let reply_to = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?.sales_email().to_string();
        let (pdf, file) = build_pdf(&state, doc, None).await?;
        let subject = { let tail = if line.is_empty() { number.to_string() } else { format!("{number} · {line}") }; crate::mail::bilingual(&format!("Penawaran Harga {tail}"), &format!("Quotation {tail}")) };
        let out = crate::mail::Outgoing {
            mailbox: Some(crate::settings::Mailbox::Sales),
            to: &to,
            subject: &subject,
            body,
            reply_to: Some(&reply_to),
            attachment: Some((format!("{file}.pdf"), pdf, "application/pdf")),
            actor: Some((user.id, &user.email)),
            priority: 3,
        };
        match crate::mail::deliver(&state, out).await {
            Ok(sent) => (sent, None),
            Err(e) => {
                tracing::error!(error = %e, %to, "could not send quotation email");
                (false, Some(e.to_string()))
            }
        }
    } else {
        (false, None)
    };
    audit(&state.db, Some(user.id), Some(&user.email), "quotation.sent", "billing_document", Some(id), Some(serde_json::json!({ "to": to, "emailed": email_sent }))).await?;
    page(
        &state,
        &headers,
        Some(&user),
        "staff/quote_sent.html",
        context! {
            title => "Quotation Sent", subtitle => number, link, email => to, id,
            smtp_configured, email_sent, email_error,
        },
    )
    .await
}

// ───────────── Accepting a quotation ─────────────

/// Records the customer's acceptance; for a prospect, sends the registration invitation.
/// Returns whether an invitation was emailed.
/// Pilihan pelanggan saat menyetujui: tanggal instalasi dan periode tagihan bulanan.
fn schedule_choice(state: &AppState, f: &FormData, back: &str) -> AppResult<(Option<chrono::NaiveDate>, Option<String>)> {
    let date = match f.opt("install_date").filter(|d| !d.trim().is_empty()) {
        Some(d) => {
            let d = chrono::NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").map_err(|_| AppError::flash(back, "Enter a valid installation date."))?;
            if d < local_today(state) {
                return Err(AppError::flash(back, "The installation date cannot be in the past."));
            }
            Some(d)
        }
        None => None,
    };
    Ok((date, f.opt("bill_period").filter(|p| matches!(p.as_str(), "MONTHLY" | "QUARTERLY"))))
}

async fn accept(state: &AppState, doc: &BillingDoc, via: &str, name: &str, terms: Option<String>, schedule: (Option<chrono::NaiveDate>, Option<String>), actor: Option<(Uuid, &str)>) -> AppResult<bool> {
    let allowed = super::docs::payment_options(state, doc.id, doc.service_line.as_deref(), doc.dp70_allowed).await?;
    let terms = terms.filter(|t| allowed.iter().any(|a| a == t));
    let res = sqlx::query(
        "UPDATE billing_documents SET accepted_at = now(), accepted_via = $2, accepted_name = $3, payment_terms = COALESCE($4, payment_terms),
                install_date = COALESCE($5, install_date), bill_period = COALESCE($6, bill_period),
                status = CASE WHEN status = 'APPROVED' THEN 'SENT'::billing_doc_status ELSE status END
         WHERE id = $1 AND doc_type = 'QUO' AND accepted_at IS NULL AND status IN ('APPROVED', 'SENT')",
    )
    .bind(doc.id)
    .bind(via)
    .bind(name)
    .bind(&terms)
    .bind(schedule.0)
    .bind(&schedule.1)
    .execute(&state.db)
    .await?;
    if res.rows_affected() != 1 {
        return Err(AppError::BadRequest("This quotation can no longer be accepted.".into()));
    }
    // Simpan salinan S&K saat disetujui (perubahan template di Pengaturan hanya berlaku untuk penawaran baru).
    let items = super::shared::doc_items(&state.db, doc.id).await?;
    let descs: Vec<&str> = items.iter().map(|i| i.description.as_str()).collect();
    let key = super::billing_pdf::sk_key_for(&state.db, doc.service_line.as_deref(), &descs).await?;
    let points = super::billing_pdf::sk_points_for(&state.db, None, &key, doc.customer_id.is_none()).await?;
    sqlx::query("UPDATE billing_documents SET terms_snapshot = $2 WHERE id = $1 AND terms_snapshot IS NULL").bind(doc.id).bind(&points).execute(&state.db).await?;
    let number = doc.doc_number.clone().unwrap_or_default();
    audit(&state.db, actor.map(|a| a.0), actor.map(|a| a.1), "quotation.accepted", "billing_document", Some(doc.id), Some(serde_json::json!({ "via": via, "name": name })))
        .await?;
    sqlx::query(
        "INSERT INTO notifications (user_id, title, body, link)
         SELECT DISTINCT user_id, 'Quotation accepted', $1, $2 FROM user_roles WHERE role IN ('direktur', 'cto', 'manager')",
    )
    .bind(format!("{number} · {}", doc.customer_name))
    .bind(format!("/backend/billing/{}", doc.id))
    .execute(&state.db)
    .await?;
    // Wise Network: the subscription form (FAB) is drafted as soon as the customer is verified.
    if doc.customer_id.is_some() {
        super::docs::ensure_fab(state, doc.id, actor).await?;
    }
    let Some(pid) = doc.prospect_id.filter(|_| doc.customer_id.is_none()) else { return Ok(false) };
    let p: Option<(String, String, String, String, String)> =
        sqlx::query_as("SELECT email, customer_type::text, name, phone, status FROM prospects WHERE id = $1").bind(pid).fetch_optional(&state.db).await?;
    let Some((email, ctype, pname, phone, status)) = p else { return Ok(false) };
    let has_account: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE email = $1)").bind(&email).fetch_one(&state.db).await?;
    if has_account || !matches!(status.as_str(), "OPEN" | "INVITED") {
        return Ok(false);
    }
    let (_, sent, _) = issue_invitation(state, &email, &ctype, &pname, Some(&phone), Some(pid), actor.map(|a| a.0), actor.map(|a| a.1)).await?;
    Ok(sent)
}

/// Stores the signed scan (when given) as a SIGNED_DOCUMENT attachment awaiting review.
async fn store_signed(state: &AppState, doc: &BillingDoc, f: &FormData, uploader: Option<Uuid>, back: &str) -> AppResult<()> {
    let Some(file) = f.file("file") else { return Ok(()) };
    let stored = state.storage.save(doc.id, file).await.map_err(|m| AppError::flash(back, m))?;
    let res = sqlx::query(
        "INSERT INTO billing_attachments (document_id, customer_id, kind, storage_path, original_name, mime_type, file_size, uploaded_by)
         VALUES ($1, $2, 'SIGNED_DOCUMENT', $3, $4, $5, $6, $7)",
    )
    .bind(doc.id)
    .bind(doc.customer_id)
    .bind(&stored.path)
    .bind(clean_name(&file.file_name))
    .bind(stored.kind.mime())
    .bind(stored.size)
    .bind(uploader)
    .execute(&state.db)
    .await;
    if let Err(e) = res {
        state.storage.remove(&stored.path).await;
        return Err(e.into());
    }
    Ok(())
}

/// Shared checks for customer-side acceptance: enterprise needs the signed scan, personal ticks "agree".
fn check_acceptance(doc: &BillingDoc, f: &FormData, back: &str, staff: bool) -> AppResult<String> {
    let name = f.text("name").split_whitespace().collect::<Vec<_>>().join(" ");
    if !len_between(&name, 2, 120) {
        return Err(AppError::flash(back, "Enter the name of the person approving."));
    }
    if doc.customer_type == "ENT" && f.file("file").is_none() {
        return Err(AppError::flash(back, "Upload the signed and stamped quotation."));
    }
    if doc.customer_type == "IND" && !staff && f.opt("agree").is_none() {
        return Err(AppError::flash(back, "Tick the box to agree to the quotation."));
    }
    if let Some(file) = f.file("file") {
        crate::storage::validate(&file.file_name, &file.bytes).map_err(|m| AppError::flash(back, m))?;
    }
    Ok(name)
}

fn accepted_message(invited: bool) -> &'static str {
    if invited {
        "Quotation accepted. A registration invitation has been emailed."
    } else {
        "Quotation accepted. Thank you — our team will contact you for the next step."
    }
}

/// Staff upload the signed quotation (or record a personal customer's approval) on the customer's behalf.
pub async fn staff_accept(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, mp: Multipart) -> AppResult<Response> {
    let back = format!("/backend/billing/{id}");
    let doc = load_doc(&state, id).await?;
    let f = read_multipart(mp, &back).await?;
    let name = check_acceptance(&doc, &f, &back, true)?;
    if doc.doc_type != "QUO" || !matches!(doc.status.as_str(), "APPROVED" | "SENT") || doc.accepted_at.is_some() {
        return Err(AppError::flash(back, "Only an approved quotation that is not yet accepted can be accepted."));
    }
    let schedule = schedule_choice(&state, &f, &back)?;
    store_signed(&state, &doc, &f, Some(user.id), &back).await?;
    let invited = accept(&state, &doc, "STAFF", &name, f.opt("payment_terms"), schedule, Some((user.id, &user.email))).await.map_err(|_| AppError::flash(&back, "This quotation can no longer be accepted."))?;
    Ok(redirect_ok(&back, if invited { "Accepted on the customer's behalf. Invitation emailed to the prospect." } else { "Accepted on the customer's behalf." }))
}

/// A registered customer accepts a sent quotation from the portal.
pub async fn client_accept(State(state): State<AppState>, Client(user): Client, Path(id): Path<Uuid>, mp: Multipart) -> AppResult<Response> {
    let back = format!("/user/billing/{id}");
    let mine: Option<Uuid> = sqlx::query_scalar("SELECT d.id FROM billing_documents d JOIN customers c ON c.id = d.customer_id WHERE d.id = $1 AND c.user_id = $2")
        .bind(id)
        .bind(user.id)
        .fetch_optional(&state.db)
        .await?;
    mine.ok_or(AppError::NotFound)?;
    let doc = load_doc(&state, id).await?;
    let f = read_multipart(mp, &back).await?;
    let name = check_acceptance(&doc, &f, &back, false)?;
    if doc.doc_type != "QUO" || doc.status != "SENT" || doc.accepted_at.is_some() || valid_until(&doc) < local_today(&state) {
        return Err(AppError::flash(back, "This quotation can no longer be accepted."));
    }
    let schedule = schedule_choice(&state, &f, &back)?;
    store_signed(&state, &doc, &f, Some(user.id), &back).await?;
    let invited = accept(&state, &doc, "PORTAL", &name, f.opt("payment_terms"), schedule, Some((user.id, &user.email))).await.map_err(|_| AppError::flash(&back, "This quotation can no longer be accepted."))?;
    Ok(redirect_ok(&back, accepted_message(invited)))
}

// ───────────── Public quotation link ─────────────

async fn doc_by_token(state: &AppState, token: &str) -> AppResult<Option<BillingDoc>> {
    if token.len() != 64 || !token.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
        return Ok(None);
    }
    Ok(sqlx::query_as(&format!("{DOC_SELECT} WHERE d.accept_token_hash = $1 AND d.doc_type = 'QUO'")).bind(sha256_hex(token)).fetch_optional(&state.db).await?)
}

pub async fn public_quote(State(state): State<AppState>, headers: HeaderMap, Path(token): Path<String>) -> AppResult<Response> {
    let Some(doc) = doc_by_token(&state, &token).await? else {
        return page(&state, &headers, None, "public/quote.html", context! { invalid => true }).await;
    };
    let items = doc_items(&state.db, doc.id).await?;
    let until = valid_until(&doc);
    let expired = until < local_today(&state);
    let open = doc.status == "SENT" && doc.accepted_at.is_none() && !expired;
    let options = super::docs::payment_options(&state, doc.id, doc.service_line.as_deref(), doc.dp70_allowed).await?;
    page(&state, &headers, None, "public/quote.html", context! { doc, items, until, expired, open, token, options, invalid => false }).await
}

pub async fn public_quote_pdf(State(state): State<AppState>, Path(token): Path<String>) -> AppResult<Response> {
    let doc = doc_by_token(&state, &token).await?.filter(|d| d.status != "CANCELLED").ok_or(AppError::NotFound)?;
    let (bytes, name) = build_pdf(&state, doc, None).await?;
    Ok(pdf_response(bytes, &name))
}

pub async fn public_accept(State(state): State<AppState>, headers: HeaderMap, Path(token): Path<String>, mp: Multipart) -> AppResult<Response> {
    let back = format!("/q/{token}");
    if !security::rate_limit(&state.db, &format!("quote-accept:{}", auth::client_ip(&headers)), 20, 3600).await {
        return Err(AppError::flash(back, "Too many attempts. Try again later."));
    }
    let doc = doc_by_token(&state, &token).await?.ok_or(AppError::NotFound)?;
    let f = read_multipart(mp, &back).await?;
    let name = check_acceptance(&doc, &f, &back, false)?;
    if doc.status != "SENT" || doc.accepted_at.is_some() || valid_until(&doc) < local_today(&state) {
        return Err(AppError::flash(back, "This quotation can no longer be accepted."));
    }
    let schedule = schedule_choice(&state, &f, &back)?;
    store_signed(&state, &doc, &f, None, &back).await?;
    let invited = accept(&state, &doc, "LINK", &name, f.opt("payment_terms"), schedule, None).await.map_err(|_| AppError::flash(&back, "This quotation can no longer be accepted."))?;
    Ok(redirect_ok(&back, accepted_message(invited)))
}
