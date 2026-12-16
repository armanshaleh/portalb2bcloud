//! Stage 4b — service documents generated from customer data. 4b-1: the subscription form (FAB) for Wise Network.
//!
//! FAB flow: created automatically once a Wise Network quotation is accepted and the customer is verified (DRAFT) →
//! the customer (or staff) fills in the installation site → submitted (PENDING_APPROVAL) → CTO/Direktur approves
//! (APPROVED, PDF issued) → the customer signs: enterprise uploads the signed & stamped scan, personal clicks "Agree"
//! (SIGNED). Staff may upload the signed copy on the customer's behalf; everything is audited.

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
use chrono::{DateTime, Utc};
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
}

const DOC_SQL: &str = "SELECT s.id, s.doc_kind, s.doc_number, s.customer_id, s.quotation_id, s.service_line::text AS service_line, s.status, s.data,
        s.revision_note, s.approved_at, s.signed_at, s.signed_via, s.signed_name, s.signed_original_name, s.created_at,
        c.customer_code, c.customer_type::text AS customer_type, COALESCE(c.company_name, c.full_name, c.customer_code) AS customer_name,
        c.user_id AS customer_user_id, q.doc_number AS quotation_number
     FROM service_docs s JOIN customers c ON c.id = s.customer_id LEFT JOIN billing_documents q ON q.id = s.quotation_id";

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

#[derive(Deserialize)]
pub struct FabForm {
    install_address: String,
    site_pic: String,
    site_phone: String,
    #[serde(default)]
    submit: Option<String>,
}

/// Saves the installation site; with `submit` the FAB goes to the CTO/Direktur for approval.
async fn save_fab(state: &AppState, doc: &ServiceDoc, f: &FabForm, actor: &CurrentUser, back: &str) -> AppResult<bool> {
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
    notify_roles(state, &["direktur", "cto", "manager", "admin"], "Subscription form signed", &format!("{number} · {}", doc.customer_name), &format!("/backend/docs/{}", doc.id)).await?;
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
    page(&state, &headers, Some(&user), "doc_view.html", context! { title, subtitle => label, doc, items, staff => true, back => "/backend/docs" }).await
}

pub async fn staff_save(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<FabForm>) -> AppResult<Response> {
    let back = format!("/backend/docs/{id}");
    let doc = load(&state, id).await?;
    let submitted = save_fab(&state, &doc, &f, &user, &back).await?;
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
            notify_user(&state, doc.customer_user_id, "Subscription form ready to sign", &number, &format!("/user/docs/{id}")).await?;
            Ok(redirect_ok(&back, "Approved. The customer has been asked to sign."))
        }
        "reject" => {
            if note.is_empty() {
                return Err(AppError::flash(back, "Write what must be corrected."));
            }
            sqlx::query("UPDATE service_docs SET status = 'DRAFT', revision_note = $2 WHERE id = $1 AND status = 'PENDING_APPROVAL'").bind(id).bind(&note).execute(&state.db).await?;
            audit(&state.db, Some(user.id), Some(&user.email), "doc.returned", "service_doc", Some(id), Some(serde_json::json!({ "note": note }))).await?;
            notify_user(&state, doc.customer_user_id, "Subscription form needs a correction", &format!("{number} · {note}"), &format!("/user/docs/{id}")).await?;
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
    if doc.customer_user_id != user.id || doc.status == "CANCELLED" {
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

pub async fn client_save(State(state): State<AppState>, Client(user): Client, Path(id): Path<Uuid>, Form(f): Form<FabForm>) -> AppResult<Response> {
    let back = format!("/user/docs/{id}");
    let doc = my_doc(&state, &user, id).await?;
    let submitted = save_fab(&state, &doc, &f, &user, &back).await?;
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
    Ok(sqlx::query_as(&format!("{DOC_SQL} WHERE s.customer_id = $1 AND s.status <> 'CANCELLED' ORDER BY s.created_at DESC")).bind(customer_id).fetch_all(&state.db).await?)
}

// ───────────── Files ─────────────

fn staff_can_see(user: &CurrentUser) -> bool {
    user.caps.sales || user.caps.legal || user.caps.approve
}

/// PDF of a document: staff (sales/legal/approvers) any time; the customer once it is approved.
pub async fn pdf(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    let doc = load(&state, id).await?;
    let allowed = if user.is_staff { staff_can_see(&user) } else { doc.customer_user_id == user.id && matches!(doc.status.as_str(), "APPROVED" | "SIGNED") };
    if !allowed {
        return Err(AppError::NotFound);
    }
    let lang = user.language.clone();
    let bytes = build_fab_pdf(&state, &doc, &lang).await?;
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

async fn build_fab_pdf(state: &AppState, doc: &ServiceDoc, lang: &str) -> AppResult<Vec<u8>> {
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
    let opt = |v: &Option<String>| v.clone().unwrap_or_default();
    let mut customer_rows = vec![(t("Customer ID"), c.customer_code.clone())];
    if ent {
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
    customer_rows.extend([(t("Address"), opt(&c.address).replace('\n', ", ")), (t("Phone"), opt(&c.phone)), ("Email".to_string(), c.verified_email.clone())]);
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
    if !contact_rows.is_empty() {
        sections.push((t("Contacts"), contact_rows));
    }
    sections.push((t("Installation site"), site_rows));
    sections.push((t("Service"), vec![(t("Quotation"), quote_no.clone()), (t("Service line"), "Wise Network".to_string())]));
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
        title: if matches!(doc.status.as_str(), "DRAFT" | "PENDING_APPROVAL") { format!("{} (DRAFT)", t("SUBSCRIPTION FORM")) } else { t("SUBSCRIPTION FORM") },
        number: doc.doc_number.clone().unwrap_or_default(),
        line: Some("NETWORK".into()),
        issue_date: doc.approved_at.unwrap_or(doc.created_at).date_naive(),
        sections,
        items: items.iter().map(|i| (kind_name(&i.line_kind).to_string(), i.description.clone(), i.quantity.normalize().to_string(), i.unit_price, i.amount)).collect(),
        totals,
        terms: vec![
            format!("{} {}.", t("This form is part of quotation"), quote_no),
            t("The customer confirms that the data above is correct."),
            t("Monthly fees (MRC) are invoiced after the handover report (BAST) is signed; installation (OTC) is paid on the date set in the Berita Acara."),
            t("The service is activated according to the schedule agreed in the Berita Acara (BA)."),
        ],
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
