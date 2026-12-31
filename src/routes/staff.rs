//! Staff pages: customers & KYC, users, invitations, products & prices, pre-orders,
//! contracts, announcements, audit logs.

use super::client::AnnouncementRow;
use super::shared::*;
use crate::auth::{self, Manager, Staff};
use crate::calc;
use crate::error::{AppError, AppResult};
use crate::flash::{redirect, redirect_ok};
use crate::render::page;
use crate::security::{self, sha256_hex, valid_email};
use crate::state::AppState;
use crate::util::{audit, len_between, parse_date, parse_money, read_multipart};
use axum::extract::{Multipart, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::Form;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use minijinja::context;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ───────────── Customers & verification ─────────────

#[derive(Serialize, sqlx::FromRow)]
struct CustomerListRow {
    id: Uuid,
    customer_code: String,
    customer_type: String,
    status: String,
    name: String,
    verified_email: String,
    created_at: DateTime<Utc>,
}

#[derive(Deserialize)]
pub struct SearchQuery {
    q: Option<String>,
    tab: Option<String>,
}

pub async fn dashboard(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<SearchQuery>) -> AppResult<Response> {
    // Investors see the overview only, never customer records.
    let scope = super::am::Scope::load(&state.db, &user).await?;
    let mut customers: Vec<CustomerListRow> = if user.caps.investor { Vec::new() } else { sqlx::query_as(
        "SELECT id, customer_code, customer_type::text AS customer_type, status::text AS status,
                COALESCE(company_name, full_name, verified_email) AS name, verified_email, created_at
         FROM customers WHERE archived_at IS NULL ORDER BY created_at DESC",
    )
    .fetch_all(&state.db)
    .await? };
    if let Some(s) = &scope {
        customers.retain(|c| s.customer(c.id));
    }
    let search = q.q.unwrap_or_default().trim().to_lowercase();
    let pending: Vec<&CustomerListRow> = customers.iter().filter(|c| c.status == "PENDING_VERIFICATION").collect();
    let count = |s: &str| customers.iter().filter(|c| c.status == s).count();
    let filtered: Vec<&CustomerListRow> = customers
        .iter()
        .filter(|c| search.is_empty() || format!("{} {} {}", c.customer_code, c.name, c.verified_email).to_lowercase().contains(&search))
        .collect();
    let ov = overview(&state.db, None).await?;
    // "Perlu Tindakan": notifikasi belum dibaca, teks sudah diterjemahkan (untuk aplikasi).
    let lang = crate::i18n::resolve(&headers, Some(user.language.as_str()));
    let todo: Vec<serde_json::Value> = sqlx::query_as::<_, (Uuid, String, Option<String>, Option<String>, DateTime<Utc>)>(
        "SELECT id, title, body, link, created_at FROM notifications WHERE user_id = $1 AND read_at IS NULL ORDER BY created_at DESC LIMIT 5",
    )
    .bind(user.id)
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|(id, title, body, link, at)| {
        serde_json::json!({
            "id": id,
            "title": crate::render::title_words(&crate::render::status_words_in(lang, &crate::i18n::tr_in(lang, &title))),
            "body": body.map(|b| crate::render::status_words_in(lang, &crate::i18n::tr_in(lang, &b))),
            "link": link, "created_at": at,
        })
    })
    .collect();
    page(
        &state,
        &headers,
        Some(&user),
        "staff/dashboard.html",
        context! {
            title => "Overview", subtitle => crate::render::BRAND_LEGAL,
            ov, pending, filtered, search, todo, tab => q.tab.unwrap_or_else(|| "queue".into()),
            n_pending => pending.len(), n_verified => count("VERIFIED"), n_suspended => count("SUSPENDED"), n_total => customers.len(),
        },
    )
    .await
}

#[derive(Serialize, sqlx::FromRow)]
struct CustomerDetail {
    id: Uuid,
    user_id: Uuid,
    customer_code: String,
    customer_type: String,
    status: String,
    company_name: Option<String>,
    npwp_number: Option<String>,
    nib_number: Option<String>,
    kemenkumham_sk: Option<String>,
    director_name: Option<String>,
    director_ktp_number: Option<String>,
    full_name: Option<String>,
    ktp_number: Option<String>,
    verified_email: String,
    rejection_reason: Option<String>,
    verified_at: Option<DateTime<Utc>>,
    archived_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    merge_invoices: bool,
    address: Option<String>,
    phone: Option<String>,
}

#[derive(Deserialize)]
pub struct AddressForm {
    address: String,
    phone: String,
}

/// Billing address and phone printed under "Bill to" on documents.
pub async fn customer_address(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<AddressForm>) -> AppResult<Response> {
    let back = format!("/backend/customers/{id}");
    let Some(address) = crate::util::clean_address(&f.address) else {
        return Err(AppError::flash(&back, "Enter the full address (up to four lines)."));
    };
    crate::util::check_field("Address", "address", &address.replace('\n', " ")).map_err(|m| AppError::flash(&back, m))?;
    if !crate::util::valid_phone(&f.phone) {
        return Err(AppError::flash(&back, "Enter a valid phone number."));
    }
    let res = sqlx::query("UPDATE customers SET address = $2, phone = $3, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(&address)
        .bind(f.phone.trim())
        .execute(&state.db)
        .await?;
    if res.rows_affected() != 1 {
        return Err(AppError::NotFound);
    }
    audit(&state.db, Some(user.id), Some(&user.email), "customer.address", "customer", Some(id), None).await?;
    Ok(redirect_ok(&back, "Address and phone saved."))
}

#[derive(Deserialize)]
pub struct MergeForm {
    merge: Option<String>,
}

/// Turns invoice merging on/off: merged invoices carry the company logo and a 7-day term.
pub async fn merge_invoices(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<MergeForm>) -> AppResult<Response> {
    let back = format!("/backend/customers/{id}");
    let on = f.merge.is_some();
    let res = sqlx::query("UPDATE customers SET merge_invoices = $2 WHERE id = $1").bind(id).bind(on).execute(&state.db).await?;
    if res.rows_affected() != 1 {
        return Err(AppError::NotFound);
    }
    audit(&state.db, Some(user.id), Some(&user.email), "customer.merge_invoices", "customer", Some(id), Some(serde_json::json!({ "merge": on }))).await?;
    Ok(redirect_ok(&back, if on { "Invoices will be merged into one." } else { "Invoices will be split per service line." }))
}

/// Alamat dan titik dari permintaan Wise Network yang masih terbuka, untuk mengisi awal cek coverage.
async fn coverage_suggest(db: &sqlx::PgPool, customer: Uuid) -> AppResult<Option<(String, String, String, String, String)>> {
    Ok(sqlx::query_as(
        "SELECT location, coords, point_b, point_a, net_type FROM (
             SELECT location, coords, point_b, point_a, net_type, created_at FROM service_inquiries WHERE customer_id = $1 AND service_line = 'NETWORK' AND status = 'OPEN'
             UNION ALL SELECT location, coords, point_b, point_a, net_type, created_at FROM pre_orders WHERE customer_id = $1 AND net_type <> '' AND status = 'PENDING_APPROVAL') x
         WHERE location <> '' ORDER BY created_at DESC LIMIT 1")
        .bind(customer)
        .fetch_optional(db)
        .await?)
}

pub async fn customer_detail(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let c: CustomerDetail = sqlx::query_as(
        "SELECT id, user_id, customer_code, customer_type::text AS customer_type, status::text AS status, company_name, npwp_number, nib_number,
                kemenkumham_sk, director_name, director_ktp_number, full_name, ktp_number, verified_email, rejection_reason, verified_at, archived_at, created_at,
                merge_invoices, address, phone
         FROM customers WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)?;
    #[derive(Serialize, sqlx::FromRow)]
    struct Contact {
        contact_type: String,
        name: String,
        email: String,
        phone: Option<String>,
        position: Option<String>,
    }
    #[derive(Serialize, sqlx::FromRow)]
    struct Doc {
        id: Uuid,
        doc_type: String,
        original_name: String,
        file_size: i64,
        status: String,
        review_note: Option<String>,
    }
    #[derive(Serialize, sqlx::FromRow)]
    struct Note {
        note: String,
        author_email: Option<String>,
        created_at: DateTime<Utc>,
    }
    let contacts: Vec<Contact> =
        sqlx::query_as("SELECT contact_type::text AS contact_type, name, email, phone, position FROM customer_contacts WHERE customer_id = $1 ORDER BY contact_type")
            .bind(id)
            .fetch_all(&state.db)
            .await?;
    let documents: Vec<Doc> = sqlx::query_as(
        "SELECT id, doc_type::text AS doc_type, original_name, file_size, status::text AS status, review_note FROM legal_documents WHERE customer_id = $1 ORDER BY created_at",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    let notes: Vec<Note> = sqlx::query_as("SELECT note, author_email, created_at FROM admin_notes WHERE customer_id = $1 ORDER BY created_at DESC")
        .bind(id)
        .fetch_all(&state.db)
        .await?;
    let services: Vec<super::services::ServiceRow> =
        sqlx::query_as(&format!("{} WHERE s.customer_id = $1 ORDER BY s.created_at DESC", super::services::SERVICE_SELECT)).bind(id).fetch_all(&state.db).await?;
    let title = format!("{} - {}", c.customer_code, c.company_name.clone().or(c.full_name.clone()).unwrap_or_default());
    // Verifikasi 2 level + data akta/SK (migrasi 0026/0027).
    let kyc: serde_json::Value = sqlx::query_scalar(
        "SELECT json_build_object('level', customer_verification_level(id), 'website', website, 'business_type', business_type, 'city', city, 'province', province,
                'postal_code', postal_code, 'director_position', director_position, 'director_phone', director_phone, 'director_email', director_email,
                'akta_pendirian', concat_ws(', ', akta_pendirian_no, to_char(akta_pendirian_date, 'DD-MM-YYYY'), akta_pendirian_notary),
                'akta_perubahan', CASE WHEN no_akta_perubahan THEN 'none' ELSE concat_ws(', ', akta_perubahan_no, to_char(akta_perubahan_date, 'DD-MM-YYYY'), akta_perubahan_notary) END,
                'sk_date', to_char(kemenkumham_sk_date, 'DD-MM-YYYY'), 'billing_address', billing_address)
         FROM customers WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&state.db)
    .await?;
    let am: Option<Uuid> = sqlx::query_scalar("SELECT account_manager_id FROM customers WHERE id = $1").bind(id).fetch_one(&state.db).await?;
    let manager = super::am::name_of(&state.db, am).await?;
    let managers = if user.caps.approve { super::am::sales_staff(&state.db).await? } else { Vec::new() };
    page(
        &state,
        &headers,
        Some(&user),
        "staff/customer.html",
        context! { title, subtitle => c.verified_email.clone(), manager, can_move => user.caps.approve, managers, c, contacts, documents, notes, services, kyc, promises => super::collections::promises_for(&state, id).await?, coverage => super::coverage::list(&state.db, None, Some(id)).await?, can_check => user.caps.sales, coverage_suggest => coverage_suggest(&state.db, id).await?, interconnect_points => crate::settings::interconnect_list(&crate::settings::CompanySettings::load(&state.db, &state.cfg).await?.interconnect_points) },
    )
    .await
}

#[derive(Deserialize)]
pub struct StatusForm {
    action: String,
    note: Option<String>,
    back: Option<String>,
}

pub async fn customer_status(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<StatusForm>) -> AppResult<Response> {
    let back = f.back.filter(|b| b.starts_with("/backend/")).unwrap_or_else(|| format!("/backend/customers/{id}"));
    let note = f.note.as_deref().map(str::trim).unwrap_or("").to_string();
    let current: String = sqlx::query_scalar("SELECT status::text FROM customers WHERE id = $1 AND archived_at IS NULL")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;
    // Explicit transitions (the original accepted any action from any state).
    let note_short: String = note.chars().take(1000).collect();
    let (q, msg) = match (f.action.as_str(), current.as_str()) {
        ("verify", "PENDING_VERIFICATION" | "REJECTED") => (
            sqlx::query("UPDATE customers SET status = 'VERIFIED', verified_at = now(), verified_by = $2, rejection_reason = NULL WHERE id = $1").bind(id).bind(user.id),
            "Customer verified.",
        ),
        ("reject", "PENDING_VERIFICATION") => {
            if note.is_empty() {
                return Err(AppError::flash(back, "Revision notes are required for rejection."));
            }
            (sqlx::query("UPDATE customers SET status = 'REJECTED', rejection_reason = $2 WHERE id = $1").bind(id).bind(&note_short), "Registration rejected.")
        }
        ("suspend", "VERIFIED") => (sqlx::query("UPDATE customers SET status = 'SUSPENDED' WHERE id = $1").bind(id), "Customer suspended."),
        ("reactivate", "SUSPENDED") => (sqlx::query("UPDATE customers SET status = 'VERIFIED', rejection_reason = NULL WHERE id = $1").bind(id), "Customer re-activated."),
        _ => return Err(AppError::flash(back, "That action does not apply to the customer's current status.")),
    };
    let mut tx = state.db.begin().await?;
    q.execute(&mut *tx).await?;
    if f.action == "verify" {
        sqlx::query("UPDATE legal_documents SET status = 'VERIFIED', reviewed_by = $2, reviewed_at = now() WHERE customer_id = $1 AND status = 'PENDING'")
            .bind(id)
            .bind(user.id)
            .execute(&mut *tx)
            .await?;
    }
    audit(&mut *tx, Some(user.id), Some(&user.email), &format!("customer.{}", f.action), "customer", Some(id), Some(serde_json::json!({ "note": note }))).await?;
    tx.commit().await?;
    if f.action == "verify" {
        super::docs::ensure_fabs_for_customer(&state, id, Some((user.id, &user.email))).await?;
    }
    if f.action == "suspend" {
        return Ok(crate::flash::redirect_ok_undo(&back, msg, &format!("/backend/customers/{id}/status?action=reactivate")));
    }
    Ok(redirect_ok(&back, msg))
}

#[derive(Deserialize)]
pub struct DocReviewForm {
    action: String,
    note: Option<String>,
}

/// Per-document KYC review: accept or ask the customer for a new upload (with a reason).
pub async fn review_document(State(state): State<AppState>, Staff(user): Staff, Path((id, doc_id)): Path<(Uuid, Uuid)>, Form(f): Form<DocReviewForm>) -> AppResult<Response> {
    let back = format!("/backend/customers/{id}");
    let note: String = f.note.unwrap_or_default().trim().chars().take(500).collect();
    let status = match f.action.as_str() {
        "verify" => "VERIFIED",
        "reject" if !note.is_empty() => "REJECTED",
        "reject" => return Err(AppError::flash(back, "Tell the customer what is wrong with the document.")),
        _ => return Err(AppError::BadRequest("Unknown action".into())),
    };
    let res = sqlx::query(
        "UPDATE legal_documents SET status = $3::legal_doc_status, review_note = NULLIF($4, ''), reviewed_by = $5, reviewed_at = now() WHERE id = $1 AND customer_id = $2",
    )
    .bind(doc_id)
    .bind(id)
    .bind(status)
    .bind(&note)
    .bind(user.id)
    .execute(&state.db)
    .await?;
    if res.rows_affected() != 1 {
        return Err(AppError::NotFound);
    }
    audit(&state.db, Some(user.id), Some(&user.email), &format!("document.{}", f.action), "legal_document", Some(doc_id), Some(serde_json::json!({ "customer": id, "note": note }))).await?;
    Ok(redirect_ok(&back, if status == "VERIFIED" { "Document accepted." } else { "Document rejected; the customer was asked for a new upload." }))
}

#[derive(Deserialize)]
pub struct NoteForm {
    note: String,
}

pub async fn customer_note(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<NoteForm>) -> AppResult<Response> {
    let back = format!("/backend/customers/{id}");
    let note = f.note.trim();
    if note.is_empty() {
        return Err(AppError::flash(back, "Note is empty."));
    }
    sqlx::query("INSERT INTO admin_notes (customer_id, author_id, author_email, note) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(user.id)
        .bind(&user.email)
        .bind(note.chars().take(2000).collect::<String>())
        .execute(&state.db)
        .await?;
    Ok(redirect_ok(&back, "Internal note saved."))
}

// ───────────── Users, staff, archive, invitations ─────────────

#[derive(Serialize, sqlx::FromRow)]
pub struct StaffRow {
    id: Uuid,
    email: String,
    full_name: String,
    roles: Vec<String>,
    staff_level: Option<String>,
    divisions: Vec<String>,
    disabled: bool,
    totp: bool,
    last_sign_in_at: Option<DateTime<Utc>>,
    employee_code: Option<String>,
    phone: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct ManagedCustomer {
    id: Uuid,
    user_id: Uuid,
    customer_code: String,
    name: String,
    verified_email: String,
    status: String,
    archived_at: Option<DateTime<Utc>>,
    last_sign_in_at: Option<DateTime<Utc>>,
    /// NONE / BASIC / ADVANCED (migrasi 0026, `customer_verification_level`).
    verification_level: Option<String>,
    /// Dokumen Verifikasi Lanjutan yang menunggu review staf.
    advanced_pending: bool,
    customer_type: String,
    verified_at: Option<DateTime<Utc>>,
    active_services: i64,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct InvitationRow {
    id: Uuid,
    email: String,
    customer_type: String,
    display_name: String,
    state: String,
    created_at: DateTime<Utc>,
    /// Older invitations to the same email (revoked or expired), folded into this row.
    earlier: i64,
}

#[derive(Deserialize)]
pub struct UsersQuery {
    tab: Option<String>,
    view: Option<String>,
}

/// Everything the Users page shows, for the HTML page and the JSON API alike.
pub struct UsersData {
    pub staff: Vec<StaffRow>,
    pub customers: Vec<ManagedCustomer>,
    pub invitations: Vec<InvitationRow>,
    pub view: String,
}

pub async fn users_data(state: &AppState, view: Option<String>) -> AppResult<UsersData> {
    let staff: Vec<StaffRow> = sqlx::query_as(
        "SELECT u.id, u.email, u.full_name, COALESCE(array_agg(r.role::text ORDER BY r.role) FILTER (WHERE r.role IS NOT NULL), '{}') AS roles, u.staff_level, u.divisions,
                u.disabled_at IS NOT NULL AS disabled, u.totp_enabled_at IS NOT NULL AS totp, u.last_sign_in_at, u.employee_code, u.phone
         FROM users u LEFT JOIN user_roles r ON r.user_id = u.id AND r.role <> 'client'
         WHERE u.staff_level IS NOT NULL
         GROUP BY u.id ORDER BY array_position(ARRAY['ADMINISTRATOR','CLEVEL','MANAGER','STAFF','INVESTOR'], u.staff_level), u.full_name, u.email",
    )
    .fetch_all(&state.db)
    .await?;
    let view = view.unwrap_or_else(|| "active".into());
    let customers: Vec<ManagedCustomer> = sqlx::query_as(
        "SELECT c.id, c.user_id, c.customer_code, COALESCE(c.company_name, c.full_name, '-') AS name, c.verified_email, c.status::text AS status, c.archived_at,
                u.last_sign_in_at, customer_verification_level(c.id) AS verification_level,
                EXISTS (SELECT 1 FROM legal_documents d WHERE d.customer_id = c.id AND d.status = 'PENDING'
                        AND d.doc_type::text IN ('AKTA', 'AKTA_PERUBAHAN', 'SK_KEMENKUMHAM', 'NIB')) AS advanced_pending,
                c.customer_type::text AS customer_type, c.verified_at,
                (SELECT count(*) FROM user_services s WHERE s.customer_id = c.id AND s.status = 'ACTIVE') AS active_services
         FROM customers c LEFT JOIN users u ON u.id = c.user_id WHERE (c.archived_at IS NOT NULL) = $1 ORDER BY c.created_at DESC",
    )
    .bind(view == "archived")
    .fetch_all(&state.db)
    .await?;
    // One row per email: the latest invitation, with older (revoked/expired) ones counted, not listed.
    let invitations: Vec<InvitationRow> = sqlx::query_as(
        "SELECT * FROM (
           SELECT DISTINCT ON (lower(email)) id, email, customer_type::text AS customer_type, display_name, created_at,
                  CASE WHEN accepted_at IS NOT NULL THEN 'Accepted' WHEN revoked_at IS NOT NULL THEN 'Revoked'
                       WHEN expires_at < now() THEN 'Expired' ELSE 'Awaiting sign-up' END AS state,
                  (count(*) OVER (PARTITION BY lower(email)) - 1) AS earlier
           FROM client_invitations ORDER BY lower(email), created_at DESC
         ) latest ORDER BY created_at DESC LIMIT 300",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(UsersData { staff, customers, invitations, view })
}

pub async fn users(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<UsersQuery>) -> AppResult<Response> {
    let UsersData { staff, customers, invitations, view } = users_data(&state, q.view.clone()).await?;
    // Staff accounts: Direktur & CTO; customers & invitations: Direktur, CTO, Admin.
    let tab = match q.tab.as_deref() {
        Some("staff") if user.caps.manage_staff => "staff".to_string(),
        Some("customers") if user.caps.customers => "customers".to_string(),
        _ if view != "active" && user.caps.customers => "customers".to_string(),
        _ if user.caps.manage_staff => "staff".to_string(),
        _ => "customers".to_string(),
    };
    page(
        &state,
        &headers,
        Some(&user),
        "staff/users.html",
        context! {
            title => "Users", subtitle => "Staff accounts, passwords, customer archive, invitations",
            staff, customers, invitations, tab, view, suggested_password => security::generate_password(),
            levels => auth::LEVELS, divisions => auth::DIVISIONS,
        },
    )
    .await
}

#[derive(Deserialize)]
pub struct NewStaffForm {
    name: String,
    email: String,
    #[serde(default)]
    level: String,
    #[serde(default)]
    divisions: Vec<String>,
    password: String,
    #[serde(default)]
    employee_code: String,
    #[serde(default)]
    phone: String,
}

/// Who may hand out a level: the Administrator any level; C Level only Manager and Staff.
fn can_grant(user: &auth::CurrentUser, level: &str) -> bool {
    user.is_superuser || (user.level.as_deref() == Some("CLEVEL") && matches!(level, "MANAGER" | "STAFF"))
}

/// A valid level with its divisions (required for Manager and Staff, dropped for the others).
fn checked_level(user: &auth::CurrentUser, level: &str, divisions: &[String], back: &str) -> AppResult<(String, Vec<String>)> {
    if !auth::LEVELS.iter().any(|(c, _)| *c == level) {
        return Err(AppError::flash(back, "Choose a level."));
    }
    if !can_grant(user, level) {
        return Err(AppError::flash(back, "Only the Administrator can give this level."));
    }
    let mut divs: Vec<String> = Vec::new();
    if matches!(level, "MANAGER" | "STAFF") {
        for d in divisions {
            if !auth::DIVISIONS.iter().any(|(c, _)| c == d) {
                return Err(AppError::flash(back, "Unknown division."));
            }
            if !divs.contains(d) {
                divs.push(d.clone());
            }
        }
        if divs.is_empty() {
            return Err(AppError::flash(back, "Choose at least one division."));
        }
    }
    Ok((level.to_string(), divs))
}

/// Saves level + divisions and the derived roles used for notifications.
async fn store_level(tx: &mut sqlx::PgConnection, id: Uuid, level: &str, divisions: &[String]) -> AppResult<()> {
    sqlx::query("UPDATE users SET staff_level = $2, divisions = $3 WHERE id = $1").bind(id).bind(level).bind(divisions).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM user_roles WHERE user_id = $1 AND role::text <> 'client'").bind(id).execute(&mut *tx).await?;
    for r in auth::derived_roles(level, divisions) {
        sqlx::query("INSERT INTO user_roles (user_id, role) VALUES ($1, $2::app_role) ON CONFLICT DO NOTHING").bind(id).bind(r).execute(&mut *tx).await?;
    }
    Ok(())
}

pub async fn create_staff(State(state): State<AppState>, Manager(user): Manager, axum_extra::extract::Form(f): axum_extra::extract::Form<NewStaffForm>) -> AppResult<Response> {
    let back = "/backend/users?tab=staff";
    let email = f.email.trim().to_lowercase();
    if !len_between(&f.name, 2, 100) || !valid_email(&email) {
        return Err(AppError::flash(back, "Enter a name and a valid email."));
    }
    crate::util::check_field("Name", "full_name", &f.name).map_err(|m| AppError::flash(back, m))?;
    let (level, divisions) = checked_level(&user, &f.level, &f.divisions, back)?;
    if let Some(m) = crate::util::password_problem(&f.password) {
        return Err(AppError::flash(back, m));
    }
    let hash = security::hash_password(f.password).await?;
    let mut tx = state.db.begin().await?;
    let id: Uuid = match sqlx::query_scalar("INSERT INTO users (email, password_hash, full_name) VALUES ($1, $2, $3) RETURNING id")
        .bind(&email)
        .bind(&hash)
        .bind(f.name.trim())
        .fetch_one(&mut *tx)
        .await
    {
        Ok(id) => id,
        Err(e) => {
            let e: AppError = e.into();
            return Err(if e.is_unique_violation() { AppError::flash(back, "That email already has an account.") } else { e });
        }
    };
    store_level(&mut tx, id, &level, &divisions).await?;
    store_field_data(&mut tx, id, &f.employee_code, &f.phone, back).await?;
    audit(&mut *tx, Some(user.id), Some(&user.email), "STAFF_CREATED", "user", Some(id), Some(serde_json::json!({ "email": email, "level": level, "divisions": divisions }))).await?;
    tx.commit().await?;
    Ok(redirect_ok(back, "Staff account created. Share the password securely."))
}

#[derive(Deserialize)]
pub struct LevelForm {
    #[serde(default)]
    level: String,
    #[serde(default)]
    divisions: Vec<String>,
    employee_code: Option<String>,
    phone: Option<String>,
}

/// Data teknisi yang tercetak di Work Order.
async fn store_field_data(tx: &mut sqlx::PgConnection, id: Uuid, code: &str, phone: &str, back: &str) -> AppResult<()> {
    let (code, phone) = (code.trim(), phone.trim());
    if code.chars().count() > 30 || (!phone.is_empty() && !crate::util::valid_phone(phone)) {
        return Err(AppError::flash(back, "Check the employee ID and phone number."));
    }
    sqlx::query("UPDATE users SET employee_code = NULLIF($2, ''), phone = NULLIF($3, '') WHERE id = $1").bind(id).bind(code).bind(crate::util::pretty_phone(phone)).execute(&mut *tx).await?;
    Ok(())
}

/// Changes a staff member's level and divisions. Nobody lowers their own Administrator level, and one active
/// Administrator always remains.
pub async fn set_roles(State(state): State<AppState>, Manager(user): Manager, Path(target): Path<Uuid>, axum_extra::extract::Form(f): axum_extra::extract::Form<LevelForm>) -> AppResult<Response> {
    let back = "/backend/users?tab=staff";
    guard_target(&state, &user, target, back).await?;
    let old: Option<(Option<String>, Vec<String>)> = sqlx::query_as("SELECT staff_level, divisions FROM users WHERE id = $1").bind(target).fetch_optional(&state.db).await?;
    let Some((Some(old_level), old_divs)) = old else { return Err(AppError::flash(back, "Levels are for staff accounts.")) };
    let (level, divisions) = checked_level(&user, &f.level, &f.divisions, back)?;
    if old_level == "ADMINISTRATOR" && level != "ADMINISTRATOR" {
        if target == user.id {
            return Err(AppError::flash(back, "You cannot lower your own Administrator level."));
        }
        let others: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE staff_level = 'ADMINISTRATOR' AND id <> $1 AND account_enabled(id)").bind(target).fetch_one(&state.db).await?;
        if others == 0 {
            return Err(AppError::flash(back, "At least one active Administrator must remain."));
        }
    }
    let mut tx = state.db.begin().await?;
    store_level(&mut tx, target, &level, &divisions).await?;
    if let (Some(code), Some(phone)) = (&f.employee_code, &f.phone) {
        store_field_data(&mut tx, target, code, phone, back).await?;
    }
    audit(&mut *tx, Some(user.id), Some(&user.email), "STAFF_LEVEL", "user", Some(target), Some(serde_json::json!({ "from": [old_level, old_divs.join(",")], "to": [level, divisions.join(",")] }))).await?;
    tx.commit().await?;
    Ok(redirect_ok(back, "Level updated."))
}

/// Staff accounts are managed by the Direktur & CTO (only the Direktur touches a Direktur account);
/// customer accounts by those who manage customers (Direktur, CTO, Admin).
async fn guard_target(state: &AppState, user: &auth::CurrentUser, target: Uuid, back: &str) -> AppResult<Vec<String>> {
    let roles = auth::load_roles(&state.db, target).await?;
    if roles.is_empty() {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1)").bind(target).fetch_one(&state.db).await?;
        if !exists {
            return Err(AppError::NotFound);
        }
    }
    let target_level: Option<String> = sqlx::query_scalar("SELECT staff_level FROM users WHERE id = $1").bind(target).fetch_optional(&state.db).await?.flatten();
    let is_staff_target = target_level.is_some();
    if is_staff_target && !user.caps.manage_staff {
        return Err(AppError::flash(back, "Staff accounts are managed by the Administrator or C Level."));
    }
    if let Some(l) = target_level.as_deref() {
        if target != user.id && !can_grant(user, l) {
            return Err(AppError::flash(back, "Only the Administrator can manage this account."));
        }
    }
    if !is_staff_target && !user.caps.customers {
        return Err(AppError::flash(back, "Customer accounts are managed by the Administrator, C Level or Finance/Admin."));
    }
    Ok(roles)
}

#[derive(Deserialize)]
pub struct SetPasswordForm {
    password: String,
    back: Option<String>,
}

pub async fn set_password(State(state): State<AppState>, Staff(user): Staff, Path(target): Path<Uuid>, Form(f): Form<SetPasswordForm>) -> AppResult<Response> {
    let back = f.back.filter(|b| b.starts_with("/backend/")).unwrap_or_else(|| "/backend/users".into());
    guard_target(&state, &user, target, &back).await?;
    if let Some(m) = crate::util::password_problem(&f.password) {
        return Err(AppError::flash(back, m));
    }
    let hash = security::hash_password(f.password).await?;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1").bind(target).bind(hash).execute(&state.db).await?;
    auth::revoke_all_sessions(&state.db, target).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "PASSWORD_SET", "user", Some(target), None).await?;
    Ok(redirect_ok(&back, "Password updated; the user was signed out everywhere."))
}

pub async fn send_reset_link(State(state): State<AppState>, Staff(user): Staff, Path(target): Path<Uuid>, Form(f): Form<SetPasswordFormBack>) -> AppResult<Response> {
    let back = f.back.filter(|b| b.starts_with("/backend/")).unwrap_or_else(|| "/backend/users".into());
    guard_target(&state, &user, target, &back).await?;
    let email: String = sqlx::query_scalar("SELECT email FROM users WHERE id = $1").bind(target).fetch_one(&state.db).await?;
    if !crate::settings::noreply_configured(&state) {
        return Err(AppError::flash(back, "Email is not configured (SMTP_* in the server environment). Set a password directly instead."));
    }
    if super::public::issue_reset(&state, &email).await? {
        Ok(redirect_ok(&back, "Reset link sent."))
    } else {
        Err(AppError::flash(back, "The reset email could not be sent. Check the SMTP settings or the account status."))
    }
}

#[derive(Deserialize)]
pub struct SetPasswordFormBack {
    back: Option<String>,
}

/// Admin resets a user's 2FA (lost phone); they sign in with password only and set it up again.
pub async fn reset_2fa(State(state): State<AppState>, Staff(user): Staff, Path(target): Path<Uuid>, Form(f): Form<SetPasswordFormBack>) -> AppResult<Response> {
    let back = f.back.filter(|b| b.starts_with("/backend/")).unwrap_or_else(|| "/backend/users".into());
    guard_target(&state, &user, target, &back).await?;
    sqlx::query("UPDATE users SET totp_secret = NULL, totp_enabled_at = NULL, totp_last_step = NULL WHERE id = $1").bind(target).execute(&state.db).await?;
    sqlx::query("DELETE FROM user_recovery_codes WHERE user_id = $1").bind(target).execute(&state.db).await?;
    auth::revoke_all_sessions(&state.db, target).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "2FA_RESET", "user", Some(target), None).await?;
    Ok(redirect_ok(&back, "Two-factor authentication was reset; the user must set it up again."))
}

#[derive(Deserialize)]
pub struct ActiveForm {
    active: String,
}

pub async fn set_active(State(state): State<AppState>, Manager(user): Manager, Path(target): Path<Uuid>, Form(f): Form<ActiveForm>) -> AppResult<Response> {
    let back = "/backend/users?tab=staff";
    if target == user.id {
        return Err(AppError::flash(back, "You cannot disable yourself."));
    }
    let roles = guard_target(&state, &user, target, back).await?;
    if roles.iter().any(|r| r == "direktur") {
        return Err(AppError::flash(back, "Administrator accounts cannot be disabled."));
    }
    let active = f.active == "true";
    sqlx::query("UPDATE users SET disabled_at = CASE WHEN $2 THEN NULL ELSE COALESCE(disabled_at, now()) END WHERE id = $1")
        .bind(target)
        .bind(active)
        .execute(&state.db)
        .await?;
    if !active {
        auth::revoke_all_sessions(&state.db, target).await?;
    }
    audit(&state.db, Some(user.id), Some(&user.email), if active { "STAFF_ENABLED" } else { "STAFF_DISABLED" }, "user", Some(target), None).await?;
    if !active {
        return Ok(crate::flash::redirect_ok_undo(back, "Account disabled and signed out.", &format!("/backend/users/{target}/active?active=true")));
    }
    Ok(redirect_ok(back, "Account enabled."))
}

#[derive(Deserialize)]
pub struct ArchiveForm {
    archive: String,
    confirm: Option<String>,
}

/// Archive = soft delete: billing history kept, login blocked, active services suspended - atomically.
pub async fn archive_customer(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<ArchiveForm>) -> AppResult<Response> {
    let archive = f.archive == "true";
    let back = if archive { "/backend/users?tab=customers" } else { "/backend/users?tab=customers&view=archived" };
    let (user_id, code): (Uuid, String) =
        sqlx::query_as("SELECT user_id, customer_code FROM customers WHERE id = $1").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    if archive && f.confirm.as_deref().map(str::trim) != Some(code.as_str()) {
        return Err(AppError::flash(back, format!("Type {code} to confirm archiving.")));
    }
    let mut tx = state.db.begin().await?;
    if archive {
        sqlx::query("UPDATE customers SET archived_at = now(), archived_by = $2 WHERE id = $1").bind(id).bind(user.id).execute(&mut *tx).await?;
        sqlx::query("UPDATE user_services SET status = 'SUSPENDED', suspended_at = now() WHERE customer_id = $1 AND status = 'ACTIVE'").bind(id).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM sessions WHERE user_id = $1").bind(user_id).execute(&mut *tx).await?;
    } else {
        sqlx::query("UPDATE customers SET archived_at = NULL, archived_by = NULL WHERE id = $1").bind(id).execute(&mut *tx).await?;
    }
    audit(&mut *tx, Some(user.id), Some(&user.email), if archive { "CUSTOMER_ARCHIVED" } else { "CUSTOMER_RESTORED" }, "customer", Some(id), None).await?;
    tx.commit().await?;
    Ok(redirect_ok(back, if archive { "Customer archived." } else { "Customer restored. Suspended services stay suspended until reactivated." }))
}

#[derive(Deserialize)]
pub struct InviteForm {
    email: String,
    customer_type: String,
    display_name: String,
    #[serde(default)]
    account_manager: String,
}

/// Staff create a single-use invitation; the raw token is shown once, only its SHA-256 is stored.
pub async fn create_invitation(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Form(f): Form<InviteForm>) -> AppResult<Response> {
    let back = "/backend/users?tab=customers&view=invites";
    if !user.caps.customers {
        return Err(AppError::flash("/backend/dashboard", "Invitations are managed by the Administrator, C Level or Finance/Admin."));
    }
    let email = f.email.trim().to_lowercase();
    if !valid_email(&email) || !len_between(&f.display_name, 1, 200) || !matches!(f.customer_type.as_str(), "ENT" | "IND") {
        return Err(AppError::flash(back, "Enter a name, a valid email and the account type."));
    }
    let key = if f.customer_type == "ENT" { "company_name" } else { "full_name" };
    crate::util::check_field("Name", key, &f.display_name).map_err(|m| AppError::flash(back, m))?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE email = $1) OR EXISTS (SELECT 1 FROM customers WHERE verified_email = $1)")
        .bind(&email)
        .fetch_one(&state.db)
        .await?;
    if exists {
        return Err(AppError::flash(back, "An account with this email already exists."));
    }
    let name = f.display_name.trim();
    let manager = super::am::chosen(&state.db, &user, &f.account_manager).await?;
    if super::am::taken(&state.db, manager, &f.customer_type, name, &email, "").await? {
        return Err(AppError::flash(back, super::am::taken_message(&f.customer_type)));
    }
    let (link, email_sent, email_error) = issue_invitation(&state, &email, &f.customer_type, name, None, None, Some(user.id), Some(&user.email)).await?;
    sqlx::query("UPDATE client_invitations SET account_manager_id = $2 WHERE email = $1 AND accepted_at IS NULL AND revoked_at IS NULL").bind(&email).bind(manager).execute(&state.db).await?;
    if super::api_v1::wants_json(&headers) {
        return Ok(axum::Json(serde_json::json!({
            "ok": true, "message": crate::i18n::tr("Invitation created."), "link": link, "email": email, "email_sent": email_sent, "email_error": email_error,
        }))
        .into_response());
    }
    page(
        &state,
        &headers,
        Some(&user),
        "staff/invite_ready.html",
        context! {
            title => "Invitation Ready", subtitle => "Shown only once", link, email, name,
            smtp_configured => email_sent || email_error.is_some(), email_sent, email_error,
        },
    )
    .await
}

/// Creates a single-use invitation (older open ones for the same email are revoked) and emails the link when SMTP
/// is configured. Returns `(link, email_sent, email_error)`. Used by staff invitations and by accepted quotations.
#[allow(clippy::too_many_arguments)]
pub async fn issue_invitation(
    state: &AppState,
    email: &str,
    customer_type: &str,
    name: &str,
    phone: Option<&str>,
    prospect_id: Option<Uuid>,
    by: Option<Uuid>,
    by_email: Option<&str>,
) -> AppResult<(String, bool, Option<String>)> {
    let token = security::random_hex(32);
    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE client_invitations SET revoked_at = now() WHERE email = $1 AND accepted_at IS NULL AND revoked_at IS NULL")
        .bind(email)
        .execute(&mut *tx)
        .await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO client_invitations (email, customer_type, display_name, token_hash, invited_by, phone, prospect_id)
         VALUES ($1, $2::customer_type, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(email)
    .bind(customer_type)
    .bind(name)
    .bind(sha256_hex(&token))
    .bind(by)
    .bind(phone)
    .bind(prospect_id)
    .fetch_one(&mut *tx)
    .await?;
    if let Some(pid) = prospect_id {
        sqlx::query("UPDATE prospects SET status = 'INVITED', invitation_id = $2, updated_at = now() WHERE id = $1 AND status IN ('OPEN', 'INVITED')")
            .bind(pid)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    audit(&mut *tx, by, by_email, "invitation.created", "invitation", Some(id), Some(serde_json::json!({ "email": email, "prospect": prospect_id }))).await?;
    tx.commit().await?;
    let link = format!("{}/register?token={token}", state.cfg.app_url);
    // Email the link when SMTP is configured; staff pages still show it so it can be resent by hand.
    let (email_sent, email_error) = if crate::settings::noreply_configured(state) {
        // Kanvas e-invite.
        let who = crate::mail::one_line(name);
        let body = format!(
            "# Aktivasi akun\n\nYth. {who},\n\n\
             Anda telah didaftarkan di portal pelanggan Wise Zone. Lengkapi data perusahaan dan buat kata sandi untuk mulai memakai portal.\n\n\
             [[Aktivasi Akun]] {link}\n\n\
             ~ Tautan berlaku 14 hari dan hanya bisa dipakai sekali. Jika Anda tidak merasa mendaftar, abaikan email ini."
        );
        let en = format!(
            "# Account activation\n\nDear {who},\n\n\
             You have been registered on the Wise Zone customer portal. Complete your company details and create a password to start using it.\n\n\
             [[Activate Account]] {link}\n\n\
             ~ The link is valid for 14 days and can be used once. If you did not expect this, ignore this email."
        );
        let body = crate::mail::bilingual(&body, &en);
        let subject = crate::mail::bilingual(&format!("[Wise Zone] Aktivasi akun - {who}"), &format!("[Wise Zone] Account activation - {who}"));
        let out = crate::mail::Outgoing {
            mailbox: None,
            to: email,
            subject: &subject,
            body,
            reply_to: None,
            attachment: None,
            actor: by.zip(by_email),
            priority: 2,
        };
        match crate::mail::deliver(state, out).await {
            Ok(sent) => (sent, None),
            Err(e) => {
                tracing::error!(error = %e, %email, "could not send invitation email");
                (false, Some(e.to_string()))
            }
        }
    } else {
        (false, None)
    };
    Ok((link, email_sent, email_error))
}

pub async fn revoke_invitation(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    if !user.caps.customers {
        return Err(AppError::flash("/backend/dashboard", "Invitations are managed by the Administrator, C Level or Finance/Admin."));
    }
    let back = "/backend/users?tab=customers&view=invites";
    sqlx::query("UPDATE client_invitations SET revoked_at = now() WHERE id = $1 AND accepted_at IS NULL AND revoked_at IS NULL").bind(id).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "invitation.revoked", "invitation", Some(id), None).await?;
    Ok(redirect_ok(back, "Invitation revoked."))
}

pub async fn invitations_redirect() -> Response {
    redirect("/backend/users?tab=customers&view=invites")
}

// ───────────── Products & private prices ─────────────

#[derive(Serialize, sqlx::FromRow)]
struct ProductRow {
    id: Uuid,
    code: String,
    name: String,
    category: String,
    category_id: Uuid,
    service_line: String,
    charge_type: String,
    unit_price: i64,
    setup_fee: i64,
    is_active: bool,
    is_public: bool,
    description: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
struct PriceRow {
    id: Uuid,
    customer_code: String,
    product_name: String,
    unit_price: i64,
    setup_fee: i64,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct CustomerOption {
    pub id: Uuid,
    pub customer_code: String,
    pub name: String,
}

pub async fn customer_options(db: &sqlx::PgPool, verified_only: bool) -> AppResult<Vec<CustomerOption>> {
    Ok(sqlx::query_as(
        "SELECT id, customer_code, COALESCE(company_name, full_name, customer_code) AS name FROM customers
         WHERE archived_at IS NULL AND (NOT $1 OR status = 'VERIFIED') ORDER BY customer_code",
    )
    .bind(verified_only)
    .fetch_all(db)
    .await?)
}

#[derive(Deserialize)]
pub struct ProrataQuery {
    monthly: Option<String>,
    date: Option<String>,
}

pub async fn products(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<ProrataQuery>) -> AppResult<Response> {
    let products: Vec<ProductRow> =
        sqlx::query_as(
            "SELECT p.id, p.code, p.name, pc.name AS category, p.category_id, p.service_line::text AS service_line, p.charge_type::text AS charge_type, p.unit_price, p.setup_fee, p.is_active,
                    p.is_public, p.description
             FROM products p JOIN product_categories pc ON pc.id = p.category_id ORDER BY p.service_line, pc.name, p.code",
        )
        .fetch_all(&state.db)
        .await?;
    let categories = categories(&state.db).await?;
    let scope = super::am::Scope::load(&state.db, &user).await?;
    let mut prices: Vec<PriceRow> = sqlx::query_as(
        "SELECT cp.id, c.customer_code, p.name AS product_name, cp.unit_price, cp.setup_fee
         FROM customer_prices cp JOIN customers c ON c.id = cp.customer_id JOIN products p ON p.id = cp.product_id ORDER BY cp.updated_at DESC",
    )
    .fetch_all(&state.db)
    .await?;
    let mut customers = customer_options(&state.db, false).await?;
    if let Some(s) = &scope {
        customers.retain(|c| s.customer(c.id));
        let mine: Vec<&str> = customers.iter().map(|c| c.customer_code.as_str()).collect();
        prices.retain(|p| mine.contains(&p.customer_code.as_str()));
    }
    let prorata = match (q.monthly.as_deref().and_then(parse_money), q.date.as_deref().and_then(parse_date)) {
        (Some(m), Some(d)) => Some(calc::pro_rata(m, d)),
        _ => None,
    };
    page(
        &state,
        &headers,
        Some(&user),
        "staff/products.html",
        context! { title => "Products & Pricing", subtitle => "Catalogue, categories & private prices", products, categories, prices, customers, prorata,
                   can_edit_terms => super::quote_terms::can_edit(&user), sk_choices => super::quote_terms::choices(&state.db).await?, monthly => q.monthly, date => q.date, date_parsed => q.date.as_deref().and_then(parse_date) },
    )
    .await
}

#[derive(Deserialize)]
pub struct ProductForm {
    code: String,
    name: String,
    category_id: Option<Uuid>,
    #[serde(default)]
    charge_type: String,
    unit_price: String,
    setup_fee: String,
    #[serde(default)]
    description: String,
    /// Isian SOF: lokasi layanan, daya colocation bawaan, dan produk tarif daya tambahan.
    #[serde(default)]
    location: String,
    #[serde(default)]
    power_amp: String,
    #[serde(default)]
    excess_product_id: String,
    #[serde(default)]
    uom: String,
    #[serde(default)]
    visibility: String,
    #[serde(default)]
    is_active: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
struct CategoryRow {
    id: Uuid,
    service_line: String,
    name: String,
    products: i64,
    sk_template: String,
    sk_template_id: Option<Uuid>,
    sk_name: Option<String>,
    location_need: String,
}

async fn categories(db: &sqlx::PgPool) -> AppResult<Vec<CategoryRow>> {
    Ok(sqlx::query_as(
        "SELECT pc.id, pc.service_line::text AS service_line, pc.name, count(p.id) AS products, pc.sk_template, pc.sk_template_id, t.name AS sk_name,
                COALESCE(NULLIF(pc.location_need, ''), CASE pc.service_line::text WHEN 'NETWORK' THEN 'FIBER' WHEN 'MANAGED' THEN 'OPTIONAL' ELSE 'NONE' END) AS location_need
         FROM product_categories pc LEFT JOIN products p ON p.category_id = pc.id LEFT JOIN quote_term_templates t ON t.id = pc.sk_template_id
         GROUP BY pc.id, t.name ORDER BY pc.service_line, pc.name",
    )
    .fetch_all(db)
    .await?)
}

#[derive(Deserialize)]
pub struct CategoryForm {
    service_line: String,
    name: String,
    #[serde(default)]
    sk_template: String,
    #[serde(default)]
    location_need: String,
}

fn valid_need(v: &str) -> &str {
    match v {
        "FIBER" | "BACKHAUL" | "BANDWIDTH" | "TRANSIT" | "OPTIONAL" | "NONE" => v,
        _ => "",
    }
}

/// Adds a product category under a service line (e.g. Wise Network → IP Transit).
pub async fn create_category(State(state): State<AppState>, Staff(user): Staff, Form(f): Form<CategoryForm>) -> AppResult<Response> {
    let back = "/backend/products";
    if !super::quote_terms::can_edit(&user) {
        return Err(AppError::flash(back, "Only C Level and the Director can change categories."));
    }
    let name = f.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if !len_between(&name, 2, 60) || !matches!(f.service_line.as_str(), "CLOUD" | "NETWORK" | "MANAGED") {
        return Err(AppError::flash(back, "Choose a service line and enter a category name."));
    }
    // Template S&K: Transit/KSO hanya untuk Wise Network.
    let sk = match (f.service_line.as_str(), f.sk_template.as_str()) {
        ("NETWORK", t @ ("TRANSIT" | "KSO")) => t,
        _ => "GENERAL",
    };
    let res = sqlx::query_scalar::<_, Uuid>("INSERT INTO product_categories (service_line, name, sk_template, location_need) VALUES ($1::service_line, $2, $3, $4) RETURNING id")
        .bind(&f.service_line)
        .bind(&name)
        .bind(sk)
        .bind(valid_need(&f.location_need))
        .fetch_one(&state.db)
        .await;
    match res {
        Ok(id) => {
            audit(&state.db, Some(user.id), Some(&user.email), "category.created", "product_category", Some(id), Some(serde_json::json!({ "line": f.service_line, "name": name }))).await?;
            Ok(redirect_ok(back, "Category added."))
        }
        Err(e) => {
            let e: AppError = e.into();
            Err(if e.is_unique_violation() { AppError::flash(back, "That category already exists in this service line.") } else { e })
        }
    }
}

#[derive(Deserialize)]
pub struct CategoryEditForm {
    name: String,
    #[serde(default)]
    sk_template: String,
    #[serde(default)]
    location_need: String,
}

/// Renames a category and/or changes its S&K template (Transit/KSO only for Wise Network).
pub async fn update_category(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<CategoryEditForm>) -> AppResult<Response> {
    let back = "/backend/products";
    if !super::quote_terms::can_edit(&user) {
        return Err(AppError::flash(back, "Only C Level and the Director can change categories."));
    }
    let name = f.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if !len_between(&name, 2, 60) {
        return Err(AppError::flash(back, "Enter a category name of 2 to 60 characters."));
    }
    let line: String = sqlx::query_scalar("SELECT service_line::text FROM product_categories WHERE id = $1").bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)?;
    // An extra template (its id) of the same line, or a built-in one (Transit/KSO only for Wise Network).
    let extra: Option<Uuid> = match Uuid::parse_str(&f.sk_template) {
        Ok(tid) => {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM quote_term_templates WHERE id = $1 AND service_line::text = $2)").bind(tid).bind(&line).fetch_one(&state.db).await?;
            if !ok {
                return Err(AppError::flash(back, "Choose an S&K template of this service line."));
            }
            Some(tid)
        }
        Err(_) => None,
    };
    let sk = match (line.as_str(), f.sk_template.as_str()) {
        ("NETWORK", t @ ("TRANSIT" | "KSO")) => t,
        _ => "GENERAL",
    };
    let mut tx = state.db.begin().await?;
    let res = sqlx::query("UPDATE product_categories SET name = $2, sk_template = $3, sk_template_id = $4, location_need = COALESCE(NULLIF($5, ''), location_need) WHERE id = $1").bind(id).bind(&name).bind(sk).bind(extra).bind(valid_need(&f.location_need)).execute(&mut *tx).await;
    if let Err(e) = res {
        let e: AppError = e.into();
        return Err(if e.is_unique_violation() { AppError::flash(back, "That category already exists in this service line.") } else { e });
    }
    audit(&mut *tx, Some(user.id), Some(&user.email), "category.updated", "product_category", Some(id), Some(serde_json::json!({ "name": name, "sk_template": sk }))).await?;
    tx.commit().await?;
    Ok(redirect_ok(back, "Category updated."))
}

/// Removes an unused category; categories with products stay.
pub async fn delete_category(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let back = "/backend/products";
    if !super::quote_terms::can_edit(&user) {
        return Err(AppError::flash(back, "Only C Level and the Director can change categories."));
    }
    let used: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM products WHERE category_id = $1)").bind(id).fetch_one(&state.db).await?;
    if used {
        return Err(AppError::flash(back, "This category still has products."));
    }
    sqlx::query("DELETE FROM product_categories WHERE id = $1").bind(id).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "category.deleted", "product_category", Some(id), None).await?;
    Ok(redirect_ok(back, "Category removed."))
}

/// Form Tambah/Ubah Produk (kanvas).
pub async fn product_form(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, id: Option<Path<Uuid>>) -> AppResult<Response> {
    let product: Option<ProductRow> = match &id {
        Some(Path(id)) => Some(
            sqlx::query_as(
                "SELECT p.id, p.code, p.name, pc.name AS category, p.category_id, p.service_line::text AS service_line, p.charge_type::text AS charge_type,
                        p.unit_price, p.setup_fee, p.is_active, p.is_public, p.description
                 FROM products p JOIN product_categories pc ON pc.id = p.category_id WHERE p.id = $1",
            )
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or(AppError::NotFound)?,
        ),
        None => None,
    };
    let categories = categories(&state.db).await?;
    let (title, subtitle) = match &product {
        Some(p) => (p.name.clone(), format!("{}, {}, {}", p.code, line_label(&p.service_line), p.category)),
        None => ("New Product".to_string(), "Catalogue".to_string()),
    };
    let extra: Option<(Option<String>, Option<i16>, Option<Uuid>, Option<String>)> = match &id {
        Some(Path(id)) => sqlx::query_as("SELECT location, power_amp, excess_product_id, uom FROM products WHERE id = $1").bind(id).fetch_optional(&state.db).await?,
        None => None,
    };
    let (location, power_amp, excess_product_id, uom) = extra.unwrap_or_default();
    let own = id.as_ref().map(|Path(id)| *id);
    let others: Vec<(Uuid, String, String)> = sqlx::query_as("SELECT id, code, name FROM products WHERE is_active AND id IS DISTINCT FROM $1 ORDER BY name").bind(own).fetch_all(&state.db).await?;
    page(&state, &headers, Some(&user), "staff/product_edit.html", context! { title, subtitle, product, categories, location, power_amp, excess_product_id, uom, others }).await
}

fn line_label(l: &str) -> &'static str {
    match l {
        "NETWORK" => "Wise Network",
        "MANAGED" => "Wise Managed",
        _ => "Wise Cloud",
    }
}

pub async fn create_product(State(state): State<AppState>, Staff(user): Staff, Form(f): Form<ProductForm>) -> AppResult<Response> {
    save_product(&state, &user, None, f).await
}

pub async fn update_product(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<ProductForm>) -> AppResult<Response> {
    save_product(&state, &user, Some(id), f).await
}

async fn save_product(state: &AppState, user: &auth::CurrentUser, id: Option<Uuid>, f: ProductForm) -> AppResult<Response> {
    let back = match id {
        Some(id) => format!("/backend/products/{id}"),
        None => "/backend/products/new".to_string(),
    };
    let code = f.code.trim().to_uppercase();
    // SKU baru/diubah: maks 5 karakter huruf besar + angka (kode lama yang tidak diubah tetap boleh).
    let old_code: Option<String> = match id {
        Some(id) => sqlx::query_scalar("SELECT code FROM products WHERE id = $1").bind(id).fetch_optional(&state.db).await?,
        None => None,
    };
    let code_ok = old_code.as_deref() == Some(code.as_str()) || (len_between(&code, 1, 5) && code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()));
    if !code_ok || !len_between(f.name.trim(), 1, 150) {
        return Err(AppError::flash(&back, "SKU (max 5 capital letters and digits), name and category are required."));
    }
    let line: Option<String> = match f.category_id {
        Some(cid) => sqlx::query_scalar("SELECT service_line::text FROM product_categories WHERE id = $1").bind(cid).fetch_optional(&state.db).await?,
        None => None,
    };
    let Some(line) = line else {
        return Err(AppError::flash(&back, "SKU (max 5 capital letters and digits), name and category are required."));
    };
    let charge = match f.charge_type.as_str() {
        "" | "MONTHLY" => "MONTHLY",
        "PER_ACTION" => "PER_ACTION",
        "ONE_TIME" => "ONE_TIME",
        _ => return Err(AppError::flash(&back, "Choose how the product is charged.")),
    };
    let price = parse_money(&f.unit_price).unwrap_or(0);
    let setup = if f.setup_fee.trim().is_empty() { 0 } else { parse_money(&f.setup_fee).ok_or_else(|| AppError::flash(&back, "Invalid setup fee."))? };
    let description: String = f.description.trim().chars().take(500).collect();
    let public = f.visibility != "PRIVATE";
    let res = match id {
        None => {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO products (code, name, category_id, unit_price, setup_fee, service_line, charge_type, description, is_public)
                 VALUES ($1, $2, $3, $4, $5, $6::service_line, $7::charge_type, NULLIF($8, ''), $9) RETURNING id",
            )
            .bind(&code)
            .bind(f.name.trim())
            .bind(f.category_id)
            .bind(price)
            .bind(setup)
            .bind(&line)
            .bind(charge)
            .bind(&description)
            .bind(public)
            .fetch_one(&state.db)
            .await
        }
        Some(id) => {
            sqlx::query_scalar::<_, Uuid>(
                "UPDATE products SET code = $2, name = $3, category_id = $4, unit_price = $5, setup_fee = $6, service_line = $7::service_line,
                        charge_type = $8::charge_type, description = NULLIF($9, ''), is_public = $10, is_active = $11 WHERE id = $1 RETURNING id",
            )
            .bind(id)
            .bind(&code)
            .bind(f.name.trim())
            .bind(f.category_id)
            .bind(price)
            .bind(setup)
            .bind(&line)
            .bind(charge)
            .bind(&description)
            .bind(public)
            .bind(f.is_active.is_some())
            .fetch_one(&state.db)
            .await
        }
    };
    let res = match res {
        Ok(pid) => {
            let location: String = f.location.trim().chars().take(200).collect();
            let power = match f.power_amp.trim() {
                "" => None,
                v => Some(v.parse::<i16>().ok().filter(|n| (1..=200).contains(n)).ok_or_else(|| AppError::flash(&back, "Power must be 1 to 200 A."))?),
            };
            let excess = Uuid::parse_str(f.excess_product_id.trim()).ok().filter(|x| *x != pid);
            sqlx::query("UPDATE products SET location = NULLIF($2, ''), power_amp = $3, excess_product_id = $4, uom = COALESCE(NULLIF($5, ''), 'unit') WHERE id = $1")
                .bind(pid)
                .bind(location)
                .bind(power)
                .bind(excess)
                .bind(f.uom.trim().chars().take(12).collect::<String>())
                .execute(&state.db)
                .await?;
            Ok(pid)
        }
        e => e,
    };
    match res {
        Ok(pid) => {
            audit(&state.db, Some(user.id), Some(&user.email), if id.is_some() { "product.updated" } else { "product.created" }, "product", Some(pid), Some(serde_json::json!({ "code": code }))).await?;
            Ok(redirect_ok("/backend/products", if id.is_some() { "Product saved." } else { "Product added." }))
        }
        Err(e) => {
            let e: AppError = e.into();
            Err(if e.is_unique_violation() { AppError::flash(&back, "That product code already exists.") } else { e })
        }
    }
}

pub async fn toggle_product(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    sqlx::query("UPDATE products SET is_active = NOT is_active WHERE id = $1").bind(id).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "product.toggled", "product", Some(id), None).await?;
    Ok(redirect_ok("/backend/products", "Product updated."))
}

#[derive(Deserialize)]
pub struct PriceForm {
    customer_id: Uuid,
    product_id: Uuid,
    unit_price: String,
    setup_fee: String,
}

pub async fn save_price(State(state): State<AppState>, Staff(user): Staff, Form(f): Form<PriceForm>) -> AppResult<Response> {
    let back = "/backend/products";
    let price = parse_money(&f.unit_price).ok_or_else(|| AppError::flash(back, "Enter the private price."))?;
    let setup = if f.setup_fee.trim().is_empty() { 0 } else { parse_money(&f.setup_fee).ok_or_else(|| AppError::flash(back, "Invalid setup fee."))? };
    let mut tx = state.db.begin().await?;
    if super::am::Scope::load(&state.db, &user).await?.is_some_and(|s| !s.customer(f.customer_id)) {
        return Err(AppError::NotFound);
    }
    let old: Option<(i64, i64)> = sqlx::query_as("SELECT unit_price, setup_fee FROM customer_prices WHERE customer_id = $1 AND product_id = $2")
        .bind(f.customer_id)
        .bind(f.product_id)
        .fetch_optional(&mut *tx)
        .await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO customer_prices (customer_id, product_id, unit_price, setup_fee, updated_by, updated_at) VALUES ($1, $2, $3, $4, $5, now())
         ON CONFLICT (customer_id, product_id) DO UPDATE SET unit_price = EXCLUDED.unit_price, setup_fee = EXCLUDED.setup_fee, updated_by = EXCLUDED.updated_by, updated_at = now()
         RETURNING id",
    )
    .bind(f.customer_id)
    .bind(f.product_id)
    .bind(price)
    .bind(setup)
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await?;
    audit(
        &mut *tx,
        Some(user.id),
        Some(&user.email),
        if old.is_some() { "price.update" } else { "price.insert" },
        "customer_price",
        Some(id),
        Some(serde_json::json!({ "old": old.map(|(p, s)| serde_json::json!({"unit_price": p, "setup_fee": s})), "new": { "unit_price": price, "setup_fee": setup } })),
    )
    .await?;
    tx.commit().await?;
    Ok(redirect_ok(back, "Private price saved (logged in audit trail)."))
}

pub async fn delete_price(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    if let Some(scope) = super::am::Scope::load(&state.db, &user).await? {
        let owner: Option<Uuid> = sqlx::query_scalar("SELECT customer_id FROM customer_prices WHERE id = $1").bind(id).fetch_optional(&state.db).await?;
        if !owner.is_some_and(|c| scope.customer(c)) {
            return Err(AppError::NotFound);
        }
    }
    let old: Option<(i64, i64)> = sqlx::query_as("DELETE FROM customer_prices WHERE id = $1 RETURNING unit_price, setup_fee").bind(id).fetch_optional(&state.db).await?;
    if let Some((p, s)) = old {
        audit(&state.db, Some(user.id), Some(&user.email), "price.delete", "customer_price", Some(id), Some(serde_json::json!({ "old": { "unit_price": p, "setup_fee": s } }))).await?;
    }
    Ok(redirect_ok("/backend/products", "Private price removed."))
}

// ───────────── Pre-orders ─────────────

#[derive(Serialize, sqlx::FromRow)]
struct OrderRow {
    id: Uuid,
    product_name: String,
    quantity: i32,
    billing_cycle: String,
    notes: Option<String>,
    status: String,
    review_note: Option<String>,
    customer_code: String,
    customer_name: String,
    doc_number: Option<String>,
    quotation_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    location: String,
    coords: String,
    net_type: String,
    point_a: String,
    point_b: String,
    target: String,
    attachment_name: Option<String>,
}

#[derive(Deserialize)]
pub struct TabQuery {
    tab: Option<String>,
}

pub async fn orders(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<TabQuery>) -> AppResult<Response> {
    let tab = match q.tab.as_deref() {
        Some("APPROVED") => "APPROVED",
        Some("REJECTED") => "REJECTED",
        Some("INQUIRY") => "INQUIRY",
        _ => "PENDING_APPROVAL",
    };
    let scope = super::am::Scope::load(&state.db, &user).await?;
    let mut rows: Vec<OrderRow> = sqlx::query_as(
        "SELECT o.id, p.name AS product_name, o.quantity, o.billing_cycle::text AS billing_cycle, o.notes, o.status, o.review_note,
                c.customer_code, COALESCE(c.company_name, c.full_name, c.customer_code) AS customer_name, d.doc_number, o.quotation_id, o.created_at,
                o.location, o.coords, o.net_type, o.point_a, o.point_b, o.target, o.attachment_name
         FROM pre_orders o JOIN products p ON p.id = o.product_id JOIN customers c ON c.id = o.customer_id
         LEFT JOIN billing_documents d ON d.id = o.quotation_id
         WHERE o.status = $1 ORDER BY o.created_at DESC",
    )
    .bind(tab)
    .fetch_all(&state.db)
    .await?;
    // Service Inquiry: tab "Permintaan" (OPEN); yang sudah dibuatkan SPH ikut "Disetujui", yang ditolak ikut "Ditolak".
    let inquiry_status = match tab {
        "INQUIRY" => "OPEN",
        "APPROVED" => "QUOTED",
        "REJECTED" => "REJECTED",
        _ => "",
    };
    let mut inquiries: Vec<InquiryRow> = sqlx::query_as(
        "SELECT i.id, i.customer_id, i.service_line::text AS service_line, i.need, i.location, i.coords, i.net_type, i.point_b, i.point_a, i.target, i.status, i.review_note, i.attachment_name,
                c.customer_code, COALESCE(c.company_name, c.full_name, c.customer_code) AS customer_name, d.doc_number, i.quotation_id, i.created_at, k.name AS category
         FROM service_inquiries i LEFT JOIN product_categories k ON k.id = i.category_id JOIN customers c ON c.id = i.customer_id LEFT JOIN billing_documents d ON d.id = i.quotation_id
         WHERE i.status = $1 ORDER BY i.created_at DESC LIMIT 200",
    )
    .bind(inquiry_status)
    .fetch_all(&state.db)
    .await?;
    // Sales: hanya pesanan dan permintaan pelanggan pegangannya, termasuk angkanya.
    let only = scope.as_ref().map(|_| user.id);
    if only.is_some() {
        let mine: Vec<String> = sqlx::query_scalar("SELECT customer_code FROM customers WHERE account_manager_id = $1").bind(user.id).fetch_all(&state.db).await?;
        rows.retain(|r| mine.contains(&r.customer_code));
        inquiries.retain(|r| mine.contains(&r.customer_code));
    }
    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        "WITH pre_orders AS (SELECT o.* FROM public.pre_orders o JOIN customers c ON c.id = o.customer_id WHERE $1::uuid IS NULL OR c.account_manager_id = $1),
              service_inquiries AS (SELECT i.* FROM public.service_inquiries i JOIN customers c ON c.id = i.customer_id WHERE $1::uuid IS NULL OR c.account_manager_id = $1)
         SELECT (SELECT count(*) FROM pre_orders WHERE status = 'PENDING_APPROVAL'),
                (SELECT count(*) FROM service_inquiries WHERE status = 'OPEN'),
                (SELECT count(*) FROM pre_orders WHERE status = 'APPROVED') + (SELECT count(*) FROM service_inquiries WHERE status = 'QUOTED'),
                (SELECT count(*) FROM pre_orders WHERE status = 'REJECTED') + (SELECT count(*) FROM service_inquiries WHERE status = 'REJECTED')",
    )
    .bind(only)
    .fetch_one(&state.db)
    .await?;
    let rows = if tab == "INQUIRY" { Vec::new() } else { rows };
    page(
        &state,
        &headers,
        Some(&user),
        "staff/orders.html",
        context! { title => "Orders", subtitle => "Orders & service inquiries from the customer portal", rows, inquiries, tab, counts => context! { pending => counts.0, inquiry => counts.1, approved => counts.2, rejected => counts.3 } },
    )
    .await
}

#[derive(Serialize, sqlx::FromRow)]
struct InquiryRow {
    id: Uuid,
    customer_id: Uuid,
    service_line: String,
    need: String,
    location: String,
    target: String,
    status: String,
    review_note: Option<String>,
    attachment_name: Option<String>,
    customer_code: String,
    customer_name: String,
    doc_number: Option<String>,
    quotation_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    coords: String,
    net_type: String,
    point_b: String,
    point_a: String,
    category: Option<String>,
}

#[derive(Deserialize)]
pub struct InquiryRejectForm {
    #[serde(default)]
    note: String,
}

/// Tolak Service Inquiry (alasan opsional, ditampilkan ke pelanggan).
pub async fn reject_inquiry(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<InquiryRejectForm>) -> AppResult<Response> {
    let back = "/backend/orders?tab=INQUIRY";
    if !user.caps.sales && !user.caps.approve {
        return Err(AppError::flash(back, "Service inquiries are handled by sales."));
    }
    let note: String = f.note.trim().chars().take(1000).collect();
    let owner: Option<Uuid> = sqlx::query_scalar(
        "UPDATE service_inquiries i SET status = 'REJECTED', review_note = NULLIF($2, ''), reviewed_by = $3, reviewed_at = now()
         FROM customers c WHERE i.id = $1 AND i.status = 'OPEN' AND c.id = i.customer_id RETURNING c.user_id",
    )
    .bind(id)
    .bind(&note)
    .bind(user.id)
    .fetch_optional(&state.db)
    .await?
    .flatten();
    let Some(owner) = owner else { return Err(AppError::flash(back, "This inquiry is no longer open.")) };
    sqlx::query("INSERT INTO notifications (user_id, title, body, link) VALUES ($1, 'Service inquiry declined', $2, '/user/orders?tab=inquiry')")
        .bind(owner)
        .bind(if note.is_empty() { None } else { Some(&note) })
        .execute(&state.db)
        .await?;
    audit(&state.db, Some(user.id), Some(&user.email), "inquiry.rejected", "service_inquiry", Some(id), Some(serde_json::json!({ "note": note }))).await?;
    Ok(redirect_ok(back, "Inquiry declined."))
}

pub async fn inquiry_file(State(state): State<AppState>, user: auth::CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    if !user.is_staff {
        return Err(AppError::NotFound);
    }
    let row: Option<(Option<String>, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT attachment_path, attachment_mime, attachment_name FROM service_inquiries WHERE id = $1").bind(id).fetch_optional(&state.db).await?;
    let Some((Some(path), Some(mime), name)) = row else { return Err(AppError::NotFound) };
    super::shared::serve_file(&state, &path, &mime, &name.unwrap_or_else(|| "lampiran".into()), true).await
}

pub async fn order_file(State(state): State<AppState>, user: auth::CurrentUser, Path(id): Path<Uuid>) -> AppResult<Response> {
    if !user.is_staff {
        return Err(AppError::NotFound);
    }
    let row: Option<(Option<String>, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT attachment_path, attachment_mime, attachment_name FROM pre_orders WHERE id = $1").bind(id).fetch_optional(&state.db).await?;
    let Some((Some(path), Some(mime), name)) = row else { return Err(AppError::NotFound) };
    super::shared::serve_file(&state, &path, &mime, &name.unwrap_or_else(|| "lampiran".into()), true).await
}

#[derive(Deserialize)]
pub struct ReviewForm {
    action: String,
    note: Option<String>,
}

/// Superuser approval converts a pre-order into a PENDING_APPROVAL quotation, atomically.
pub async fn review_order(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<ReviewForm>) -> AppResult<Response> {
    let back = "/backend/orders";
    if !user.caps.approve {
        return Err(AppError::flash(back, "Pre-orders are approved by C Level or the Administrator."));
    }
    let note: String = f.note.unwrap_or_default().trim().chars().take(1000).collect();
    let mut tx = state.db.begin().await?;
    #[derive(sqlx::FromRow)]
    struct Po {
        customer_id: Uuid,
        product_id: Uuid,
        quantity: i32,
        billing_cycle: String,
        notes: Option<String>,
        status: String,
        product_name: String,
        unit_price: i64,
        setup_fee: i64,
        customer_type: String,
        user_id: Uuid,
    }
    let po: Po = sqlx::query_as(
        "SELECT o.customer_id, o.product_id, o.quantity, o.billing_cycle::text AS billing_cycle, o.notes, o.status, p.name AS product_name,
                COALESCE(cp.unit_price, p.unit_price) AS unit_price, COALESCE(cp.setup_fee, p.setup_fee) AS setup_fee,
                c.customer_type::text AS customer_type, c.user_id
         FROM pre_orders o JOIN products p ON p.id = o.product_id JOIN customers c ON c.id = o.customer_id
         LEFT JOIN customer_prices cp ON cp.customer_id = o.customer_id AND cp.product_id = o.product_id
         WHERE o.id = $1 FOR UPDATE OF o",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let _ = po.product_id;
    if po.status != "PENDING_APPROVAL" {
        return Err(AppError::flash(back, "Pre-order is no longer pending."));
    }
    match f.action.as_str() {
        "reject" => {
            if note.is_empty() {
                return Err(AppError::flash(back, "Give the customer a reason for rejection."));
            }
            sqlx::query("UPDATE pre_orders SET status = 'REJECTED', review_note = $2, reviewed_by = $3, reviewed_at = now() WHERE id = $1")
                .bind(id)
                .bind(&note)
                .bind(user.id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO notifications (user_id, title, body, link) VALUES ($1, 'Pre-order rejected', $2, '/user/orders')")
                .bind(po.user_id)
                .bind(&note)
                .execute(&mut *tx)
                .await?;
            audit(&mut *tx, Some(user.id), Some(&user.email), "preorder.reject", "pre_order", Some(id), Some(serde_json::json!({ "note": note }))).await?;
            tx.commit().await?;
            Ok(redirect_ok(back, "Pre-order rejected."))
        }
        "approve" => {
            let lines = calc::preorder_lines(&po.product_name, po.unit_price, po.setup_fee, po.quantity as i64, &po.billing_cycle);
            let exempt = match lines.first() {
                Some(l) if super::billing_pdf::is_kso_quote(&state.db, Some("NETWORK"), &[&po.product_name]).await? => l.amount(),
                _ => 0,
            };
            let t = calc::compute_totals_exempt(&lines, exempt, po.customer_type == "ENT");
            let (doc_id, doc_number): (Uuid, String) = sqlx::query_as(
                "INSERT INTO billing_documents (doc_type, customer_id, notes, created_by, subtotal, dpp, vat, stamp_duty, total, service_line)
                 VALUES ('QUO', $1, $2, $3, $4, $5, $6, $7, $8,
                         (SELECT p.service_line FROM pre_orders o JOIN products p ON p.id = o.product_id WHERE o.id = $9)) RETURNING id, doc_number",
            )
            .bind(po.customer_id)
            .bind(format!("From pre-order. {}", po.notes.unwrap_or_default()).trim().to_string())
            .bind(user.id)
            .bind(t.subtotal)
            .bind(t.dpp)
            .bind(t.vat)
            .bind(t.stamp_duty)
            .bind(t.total)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            for (i, l) in lines.iter().enumerate() {
                sqlx::query("INSERT INTO billing_items (document_id, description, quantity, unit_price, amount, sort_order, line_kind) VALUES ($1,$2,$3,$4,$5,$6,$7::line_kind)")
                    .bind(doc_id)
                    .bind(&l.description)
                    .bind(l.quantity)
                    .bind(l.unit_price)
                    .bind(l.amount())
                    .bind(i as i32)
                    .bind(if i == 0 { "MRC" } else { "OTC" })
                    .execute(&mut *tx)
                    .await?;
            }
            sqlx::query("UPDATE pre_orders SET status = 'APPROVED', quotation_id = $2, review_note = NULLIF($3,''), reviewed_by = $4, reviewed_at = now() WHERE id = $1")
                .bind(id)
                .bind(doc_id)
                .bind(&note)
                .bind(user.id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO notifications (user_id, title, body, link) VALUES ($1, 'Pre-order approved', $2, '/user/orders')")
                .bind(po.user_id)
                .bind(format!("Quotation {doc_number} is being prepared."))
                .execute(&mut *tx)
                .await?;
            audit(&mut *tx, Some(user.id), Some(&user.email), "preorder.approve", "pre_order", Some(id), Some(serde_json::json!({ "quotation": doc_number }))).await?;
            tx.commit().await?;
            Ok(redirect_ok(back, &format!("Approved - quotation {doc_number} created in Billing (awaiting approval).")))
        }
        _ => Err(AppError::BadRequest("Unknown action".into())),
    }
}

// ───────────── Contracts ─────────────

pub async fn contracts(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff) -> AppResult<Response> {
    let rows: Vec<ContractRow> = sqlx::query_as(&format!("{CONTRACT_SELECT} ORDER BY k.created_at DESC")).fetch_all(&state.db).await?;
    let customers = customer_options(&state.db, false).await?;
    page(&state, &headers, Some(&user), "staff/contracts.html", context! { title => "Service Documents", subtitle => "Other documents", rows, customers }).await
}

pub async fn upload_contract(State(state): State<AppState>, Staff(user): Staff, mp: Multipart) -> AppResult<Response> {
    let back = "/backend/contracts";
    let f = read_multipart(mp, back).await?;
    let customer_id: Uuid = f.text("customer_id").parse().map_err(|_| AppError::flash(back, "Choose a customer."))?;
    let title = f.text("title");
    let ctype = f.text("contract_type");
    if !len_between(&title, 2, 200) || !matches!(ctype.as_str(), "MSA" | "SLA" | "NDA" | "ADDENDUM" | "OTHER") {
        return Err(AppError::flash(back, "Enter a title (2–200 characters) and type."));
    }
    let start = f.opt("start_date").map(|s| parse_date(&s).ok_or_else(|| AppError::flash(back, "Invalid start date."))).transpose()?;
    let end = f.opt("end_date").map(|s| parse_date(&s).ok_or_else(|| AppError::flash(back, "Invalid end date."))).transpose()?;
    if let (Some(s), Some(e)) = (start, end) {
        if e < s {
            return Err(AppError::flash(back, "End date cannot be before the start date."));
        }
    }
    let owner: Uuid = sqlx::query_scalar("SELECT user_id FROM customers WHERE id = $1 AND archived_at IS NULL")
        .bind(customer_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::flash(back, "Customer not found."))?;
    let Some(file) = f.file("file") else { return Err(AppError::flash(back, "Choose the contract file.")) };
    let stored = state.storage.save(owner, file).await.map_err(|m| AppError::flash(back, m))?;
    let res: Result<Uuid, sqlx::Error> = sqlx::query_scalar(
        "INSERT INTO contracts (customer_id, title, contract_type, file_path, mime_type, start_date, end_date, uploaded_by) VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
    )
    .bind(customer_id)
    .bind(&title)
    .bind(&ctype)
    .bind(&stored.path)
    .bind(stored.kind.mime())
    .bind(start)
    .bind(end)
    .bind(user.id)
    .fetch_one(&state.db)
    .await;
    match res {
        Ok(id) => {
            audit(&state.db, Some(user.id), Some(&user.email), "contract.uploaded", "contract", Some(id), Some(serde_json::json!({ "title": title }))).await?;
            Ok(redirect_ok(back, "Contract uploaded. The customer has been notified."))
        }
        Err(e) => {
            state.storage.remove(&stored.path).await;
            Err(e.into())
        }
    }
}

/// Deletes the record AND the stored file (the original left the file behind in storage).
pub async fn delete_contract(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let path: Option<String> = sqlx::query_scalar("DELETE FROM contracts WHERE id = $1 RETURNING file_path").bind(id).fetch_optional(&state.db).await?;
    if let Some(p) = path {
        state.storage.remove(&p).await;
        audit(&state.db, Some(user.id), Some(&user.email), "contract.deleted", "contract", Some(id), None).await?;
    }
    Ok(redirect_ok("/backend/contracts", "Contract deleted."))
}

pub async fn contract_view(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    contract_viewer(&state, &headers, &user, id, "/backend/contracts").await
}

// ───────────── Announcements ─────────────

pub async fn announcements(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff) -> AppResult<Response> {
    let rows: Vec<AnnouncementRow> =
        sqlx::query_as("SELECT id, title, body, category::text AS category, is_published, created_at FROM announcements ORDER BY created_at DESC").fetch_all(&state.db).await?;
    let rows = super::client::with_files(&state.db, rows).await?;
    page(&state, &headers, Some(&user), "staff/announcements.html", context! { title => "Announcements", subtitle => "Broadcast official updates to customers", rows }).await
}

/// Announcement attachments: up to 5 files, PDF or PNG only.
pub const ANNOUNCEMENT_MAX_FILES: usize = 5;

pub async fn create_announcement(State(state): State<AppState>, Staff(user): Staff, mp: axum::extract::Multipart) -> AppResult<Response> {
    let back = "/backend/announcements";
    let f = crate::util::read_multipart(mp, back).await?;
    let (title, body, category) = (f.text("title"), f.text("body"), f.text("category"));
    if !len_between(&title, 3, 150) || !len_between(&body, 3, 4000) || !matches!(category.as_str(), "MAINTENANCE" | "NETWORK_UPGRADE" | "INCIDENT" | "GENERAL") {
        return Err(AppError::flash(back, "Title and message are required."));
    }
    let files: Vec<&crate::storage::Upload> = f.files.iter().filter(|u| u.field == "files").collect();
    if files.len() > ANNOUNCEMENT_MAX_FILES {
        return Err(AppError::flash(back, "Attach at most 5 files."));
    }
    let mut kinds = Vec::new();
    for u in &files {
        match crate::storage::validate(&u.file_name, &u.bytes).map_err(|m| AppError::flash(back, m))? {
            crate::storage::Kind::Jpeg => return Err(AppError::flash(back, "Attachments must be PDF or PNG.")),
            k => kinds.push(k),
        }
    }
    let publish = f.text("publish") == "1";
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO announcements (title, body, category, is_published, author_id) VALUES ($1, $2, $3::announcement_category, $4, $5) RETURNING id",
    )
    .bind(title.trim())
    .bind(body.trim())
    .bind(&category)
    .bind(publish)
    .bind(user.id)
    .fetch_one(&state.db)
    .await?;
    for u in &files {
        let stored = state.storage.save(id, u).await.map_err(|m| AppError::flash(back, m))?;
        sqlx::query("INSERT INTO announcement_files (announcement_id, file_path, mime_type, original_name, file_size) VALUES ($1, $2, $3, $4, $5)")
            .bind(id)
            .bind(&stored.path)
            .bind(stored.kind.mime())
            .bind(crate::storage::clean_name(&u.file_name))
            .bind(stored.size)
            .execute(&state.db)
            .await?;
    }
    audit(&state.db, Some(user.id), Some(&user.email), "announcement.created", "announcement", Some(id), Some(serde_json::json!({ "published": publish, "files": files.len() }))).await?;
    Ok(redirect_ok(back, if publish { "Announcement published to all verified customers." } else { "Saved as draft." }))
}

pub async fn toggle_announcement(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let published: Option<bool> = sqlx::query_scalar("UPDATE announcements SET is_published = NOT is_published WHERE id = $1 RETURNING is_published").bind(id).fetch_optional(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "announcement.toggled", "announcement", Some(id), None).await?;
    if published == Some(false) {
        return Ok(crate::flash::redirect_ok_undo("/backend/announcements", "Announcement withdrawn.", &format!("/backend/announcements/{id}/toggle")));
    }
    Ok(redirect_ok("/backend/announcements", "Announcement updated."))
}

pub async fn delete_announcement(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let paths: Vec<String> = sqlx::query_scalar("SELECT file_path FROM announcement_files WHERE announcement_id = $1").bind(id).fetch_all(&state.db).await?;
    sqlx::query("DELETE FROM announcements WHERE id = $1").bind(id).execute(&state.db).await?;
    state.storage.remove_all(&paths).await;
    audit(&state.db, Some(user.id), Some(&user.email), "announcement.deleted", "announcement", Some(id), None).await?;
    Ok(redirect_ok("/backend/announcements", "Announcement deleted."))
}

// ───────────── Audit logs ─────────────

#[derive(Serialize, sqlx::FromRow)]
struct LogRow {
    id: Uuid,
    actor_id: Option<Uuid>,
    actor_email: Option<String>,
    action: String,
    entity_type: String,
    entity_id: Option<Uuid>,
    details: Option<serde_json::Value>,
    created_at: DateTime<Utc>,
    /// Nomor atau nama yang bisa dibaca untuk targetnya.
    reference: Option<String>,
    doc_type: Option<String>,
}

#[derive(Deserialize)]
pub struct LogQuery {
    from: Option<String>,
    to: Option<String>,
    r#type: Option<String>,
    q: Option<String>,
}

/// Ekspor CSV Log Audit dengan saringan yang sama (maks 10.000 baris).
pub async fn audit_csv(State(state): State<AppState>, Staff(user): Staff, Query(q): Query<LogQuery>) -> AppResult<Response> {
    let _ = &user;
    let today = local_today(&state);
    let from = q.from.as_deref().and_then(parse_date).unwrap_or(today - Duration::days(30));
    let to = q.to.as_deref().and_then(parse_date).unwrap_or(today);
    let (start, end) = day_range(&state, from, to);
    let kind = q.r#type.clone().filter(|t| matches!(t.as_str(), "BILLING" | "TICKET" | "USER"));
    let search = q.q.clone().unwrap_or_default().trim().to_lowercase();
    let rows: Vec<(DateTime<Utc>, Option<String>, String, String, Option<Uuid>, Option<serde_json::Value>)> = sqlx::query_as(
        "SELECT created_at, actor_email, action, entity_type, entity_id, details FROM audit_logs
         WHERE created_at >= $1 AND created_at < $2 AND ($3::text IS NULL
             OR ($3 = 'BILLING' AND entity_type IN ('billing_document', 'purchase_order', 'pre_order', 'service_inquiry', 'customer_price', 'email'))
             OR ($3 = 'TICKET' AND entity_type IN ('ticket', 'work_order', 'noc_task', 'network_monitor'))
             OR ($3 = 'USER' AND entity_type IN ('user', 'customer', 'invitation', 'prospect')))
           AND ($4 = '' OR lower(action || ' ' || coalesce(actor_email,'') || ' ' || coalesce(entity_id::text,'')) LIKE '%' || $4 || '%')
         ORDER BY created_at DESC LIMIT 10000",
    )
    .bind(start)
    .bind(end)
    .bind(&kind)
    .bind(&search)
    .fetch_all(&state.db)
    .await?;
    let esc = |v: &str| {
        // Cegah formula spreadsheet dan escape tanda kutip.
        let v = if v.starts_with(['=', '+', '-', '@']) { format!("'{v}") } else { v.to_string() };
        format!("\"{}\"", v.replace('"', "\"\""))
    };
    let mut out = String::from("time,actor,action,target_type,target_id,details\n");
    let off = chrono::FixedOffset::east_opt(state.cfg.tz_offset_hours * 3600).unwrap_or_else(|| chrono::FixedOffset::east_opt(7 * 3600).expect("offset"));
    for (at, actor, action, et, eid, det) in rows {
        out.push_str(&[
            esc(&at.with_timezone(&off).format("%Y-%m-%d %H:%M:%S").to_string()),
            esc(&actor.unwrap_or_else(|| "system".into())),
            esc(&action),
            esc(&et),
            esc(&eid.map(|e| e.to_string()).unwrap_or_default()),
            esc(&det.map(|d| d.to_string()).unwrap_or_default()),
        ].join(","));
        out.push('\n');
    }
    Ok((
        [(axum::http::header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()), (axum::http::header::CONTENT_DISPOSITION, format!("attachment; filename=\"audit-{from}-{to}.csv\""))],
        out,
    )
        .into_response())
}

pub fn local_today(state: &AppState) -> NaiveDate {
    (Utc::now() + Duration::hours(state.cfg.tz_offset_hours as i64)).date_naive()
}

/// [from 00:00, to+1 00:00) in local time, as UTC instants (fixes the original's `T23:59:59` cut-off).
pub fn day_range(state: &AppState, from: NaiveDate, to: NaiveDate) -> (DateTime<Utc>, DateTime<Utc>) {
    let off = Duration::hours(state.cfg.tz_offset_hours as i64);
    let start = from.and_hms_opt(0, 0, 0).unwrap().and_utc() - off;
    let end = (to + Duration::days(1)).and_hms_opt(0, 0, 0).unwrap().and_utc() - off;
    (start, end)
}

pub async fn audit_logs(
    State(state): State<AppState>,
    headers: HeaderMap,
    Staff(user): Staff,
    Query(q): Query<LogQuery>,
    Query(pq): Query<super::paging::PageQuery>,
) -> AppResult<Response> {
    use super::paging::Col;
    let today = local_today(&state);
    let from = q.from.as_deref().and_then(parse_date).unwrap_or(today - Duration::days(30));
    let to = q.to.as_deref().and_then(parse_date).unwrap_or(today);
    let (start, end) = day_range(&state, from, to);
    let kind = q.r#type.clone().filter(|t| matches!(t.as_str(), "BILLING" | "TICKET" | "USER"));
    let search = q.q.clone().unwrap_or_default().trim().to_lowercase();
    // Tab kanvas: Semua / Tagihan / Tiket / Pengguna.
    const WHERE: &str = "WHERE created_at >= $1 AND created_at < $2 AND ($3::text IS NULL
             OR ($3 = 'BILLING' AND entity_type IN ('billing_document', 'purchase_order', 'pre_order', 'service_inquiry', 'customer_price', 'email'))
             OR ($3 = 'TICKET' AND entity_type IN ('ticket', 'work_order', 'noc_task', 'network_monitor'))
             OR ($3 = 'USER' AND entity_type IN ('user', 'customer', 'invitation', 'prospect')))
           AND ($4 = '' OR lower(action || ' ' || coalesce(actor_email,'') || ' ' || coalesce(entity_id::text,'')) LIKE '%' || $4 || '%')";
    let total: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM audit_logs {WHERE}"))
        .bind(start)
        .bind(end)
        .bind(&kind)
        .bind(&search)
        .fetch_one(&state.db)
        .await?;
    // Angka tiap tab memakai saringan tanggal/pencarian yang sama, apa pun tab yang dibuka.
    let mut counts = std::collections::BTreeMap::new();
    for k in ["ALL", "BILLING", "TICKET", "USER"] {
        let n: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM audit_logs {WHERE}"))
            .bind(start)
            .bind(end)
            .bind((k != "ALL").then_some(k))
            .bind(&search)
            .fetch_one(&state.db)
            .await?;
        counts.insert(k, n);
    }
    const COLS: &[Col] = &[
        Col { key: "time", sql: "created_at" },
        Col { key: "actor", sql: "lower(coalesce(actor_email, ''))" },
        Col { key: "action", sql: "lower(action)" },
        Col { key: "target", sql: "entity_type" },
    ];
    let order = pq.order(COLS);
    let (from_s, to_s) = (from.to_string(), to.to_string());
    let filters = [("from", from_s.as_str()), ("to", to_s.as_str()), ("type", kind.as_deref().unwrap_or("")), ("q", search.as_str())];
    let (limit, offset, pager) = pq.pager(total, &order, &filters, "");
    let rows: Vec<LogRow> = sqlx::query_as(&format!(
        "SELECT id, actor_id, actor_email, action, entity_type, entity_id, details, created_at,
           CASE entity_type
             WHEN 'billing_document' THEN (SELECT doc_number FROM billing_documents x WHERE x.id = entity_id)
             WHEN 'service_doc' THEN (SELECT doc_number FROM service_docs x WHERE x.id = entity_id)
             WHEN 'ticket' THEN (SELECT ticket_no FROM tickets x WHERE x.id = entity_id)
             WHEN 'purchase_order' THEN (SELECT po_number FROM purchase_orders x WHERE x.id = entity_id)
             WHEN 'work_order' THEN (SELECT wo_number FROM work_orders x WHERE x.id = entity_id)
             WHEN 'customer' THEN (SELECT customer_code FROM customers x WHERE x.id = entity_id)
             WHEN 'user' THEN (SELECT email FROM users x WHERE x.id = entity_id)
             WHEN 'prospect' THEN (SELECT name FROM prospects x WHERE x.id = entity_id)
             WHEN 'product' THEN (SELECT code FROM products x WHERE x.id = entity_id)
             WHEN 'invitation' THEN (SELECT email FROM client_invitations x WHERE x.id = entity_id)
             WHEN 'service' THEN (SELECT service_code FROM user_services x WHERE x.id = entity_id)
             WHEN 'vendor' THEN (SELECT name FROM vendors x WHERE x.id = entity_id)
             WHEN 'announcement' THEN (SELECT title FROM announcements x WHERE x.id = entity_id)
             WHEN 'network_monitor' THEN (SELECT name FROM network_monitors x WHERE x.id = entity_id)
             WHEN 'product_category' THEN (SELECT name FROM product_categories x WHERE x.id = entity_id)
             WHEN 'email' THEN details->>'to'
           END AS reference,
           (SELECT doc_type::text FROM billing_documents x WHERE x.id = entity_id) AS doc_type
         FROM audit_logs {WHERE} ORDER BY {} LIMIT $5 OFFSET $6",
        order.clause("id DESC")
    ))
    .bind(start)
    .bind(end)
    .bind(&kind)
    .bind(&search)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.db)
    .await?;
    let types: Vec<String> = sqlx::query_scalar("SELECT DISTINCT entity_type FROM audit_logs ORDER BY 1").fetch_all(&state.db).await?;
    page(
        &state,
        &headers,
        Some(&user),
        "staff/audit_logs.html",
        context! { title => "Audit Logs", subtitle => format!("{} – {}", from.format("%d/%m/%Y"), to.format("%d/%m/%Y")), actions => rows.iter().map(|r| crate::render::audit_label(&r.action, crate::i18n::resolve(&headers, Some(user.language.as_str())))).collect::<Vec<_>>(), rows, types, counts, from => from_s, to => to_s, kind, search, pager },
    )
    .await
}

