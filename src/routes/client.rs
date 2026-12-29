//! Customer-facing pages (/user/*). Every query is scoped to the caller's own customer record.

use super::shared::*;
use crate::auth::Client;
use crate::error::{guard_to_flash, AppError, AppResult};
use crate::flash::redirect_ok;
use crate::render::page;
use crate::security::valid_email;
use crate::state::AppState;
use crate::storage::clean_name;
use crate::util::{audit, len_between, read_multipart};
use axum::extract::{Multipart, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Form;
use chrono::{DateTime, Utc};
use minijinja::context;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

async fn require_customer(state: &AppState, user_id: Uuid) -> AppResult<MyCustomer> {
    my_customer(&state.db, user_id).await?.ok_or_else(|| AppError::flash("/user/dashboard", "No customer profile is linked to this account."))
}

// ───────────── Dashboard ─────────────

#[derive(Serialize, sqlx::FromRow)]
struct ContactRow {
    contact_type: String,
    name: String,
    email: String,
    phone: Option<String>,
    position: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
struct DocRow {
    id: Uuid,
    doc_type: String,
    original_name: String,
    file_size: i64,
    status: String,
    review_note: Option<String>,
    #[sqlx(default)]
    reviewed_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, sqlx::FromRow)]
struct ServiceRow {
    id: Uuid,
    service_code: String,
    service_name: String,
    status: String,
    billing_cycle: String,
    unit_price: i64,
    activated_at: Option<DateTime<Utc>>,
    rack: Option<String>,
    u_position: Option<String>,
    ip_addresses: Option<String>,
    vlan: Option<String>,
    #[sqlx(default)]
    service_line: Option<String>,
}

pub async fn dashboard(State(state): State<AppState>, headers: HeaderMap, Client(user): Client) -> AppResult<Response> {
    let customer = my_customer(&state.db, user.id).await?;
    let ctx = match &customer {
        None => context! { customer => customer, title => "Overview" },
        Some(c) => {
            let contacts: Vec<ContactRow> = sqlx::query_as(
                "SELECT contact_type::text AS contact_type, name, email, phone, position FROM customer_contacts WHERE customer_id = $1 ORDER BY contact_type",
            )
            .bind(c.id)
            .fetch_all(&state.db)
            .await?;
            let documents: Vec<DocRow> = sqlx::query_as(
                "SELECT id, doc_type::text AS doc_type, original_name, file_size, status::text AS status, review_note, reviewed_at FROM legal_documents WHERE customer_id = $1 ORDER BY created_at",
            )
            .bind(c.id)
            .fetch_all(&state.db)
            .await?;
            let services: Vec<ServiceRow> = sqlx::query_as(
                "SELECT id, service_code, service_name, status::text AS status, billing_cycle::text AS billing_cycle, unit_price, activated_at,
                        rack, u_position, ip_addresses, vlan, service_line::text AS service_line
                 FROM user_services WHERE customer_id = $1 ORDER BY (status = 'TERMINATED'), created_at DESC",
            )
            .bind(c.id)
            .fetch_all(&state.db)
            .await?;
            let ov = if c.status == "VERIFIED" { Some(overview(&state.db, Some(c.id)).await?) } else { None };
            let trials = super::docs::trials(&state, Some(c.id), None).await?;
            let level: Option<String> = sqlx::query_scalar("SELECT customer_verification_level($1)").bind(c.id).fetch_one(&state.db).await?;
            let ent: bool = sqlx::query_scalar("SELECT customer_type = 'ENT' FROM customers WHERE id = $1").bind(c.id).fetch_one(&state.db).await?;
            let billing = contacts.iter().find(|x| x.contact_type == "BILLING");
            let technical = contacts.iter().find(|x| x.contact_type == "TECHNICAL");
            let admin = contacts.iter().find(|x| x.contact_type == "ADMIN");
            let legal = contacts.iter().find(|x| x.contact_type == "LEGAL");
            context! {
                title => "Overview",
                subtitle => format!("{} · Wise Zone", c.customer_code),
                customer => c, contacts => &contacts, billing, technical, admin, legal, documents, services, ov, level, ent, trials,
            }
        }
    };
    page(&state, &headers, Some(&user), "client/dashboard.html", ctx).await
}

#[derive(Deserialize)]
pub struct ContactsForm {
    billing_name: String,
    billing_email: String,
    billing_phone: String,
    billing_position: String,
    technical_name: String,
    technical_email: String,
    technical_phone: String,
    technical_position: String,
    // Opsional (Formulir Berlangganan): kosongkan nama untuk menghapus.
    #[serde(default)]
    admin_name: String,
    #[serde(default)]
    admin_email: String,
    #[serde(default)]
    admin_phone: String,
    #[serde(default)]
    admin_position: String,
    #[serde(default)]
    legal_name: String,
    #[serde(default)]
    legal_email: String,
    #[serde(default)]
    legal_phone: String,
    #[serde(default)]
    legal_position: String,
}

fn valid_phone(p: &str) -> bool {
    p.len() <= 30 && p.chars().all(|c| c.is_ascii_digit() || "+-() ".contains(c))
}

/// Client keeps their own Billing and Technical PIC current (ENT accounts).
pub async fn save_contacts(State(state): State<AppState>, Client(user): Client, Form(f): Form<ContactsForm>) -> AppResult<Response> {
    let c = require_customer(&state, user.id).await?;
    let back = "/user/dashboard";
    if c.customer_type != "ENT" {
        return Err(AppError::flash(back, "Personal accounts have a single contact; ask support to change it."));
    }
    let rows = [
        ("BILLING", &f.billing_name, &f.billing_email, &f.billing_phone, &f.billing_position),
        ("TECHNICAL", &f.technical_name, &f.technical_email, &f.technical_phone, &f.technical_position),
    ];
    for (t, name, email, phone, pos) in &rows {
        if !len_between(name, 2, 120) || !valid_email(email) || !valid_phone(phone.trim()) || pos.trim().chars().count() > 100 {
            return Err(AppError::flash(back, format!("{t}: enter a name, a valid email and a valid phone.")));
        }
    }
    let optional = [
        ("ADMIN", &f.admin_name, &f.admin_email, &f.admin_phone, &f.admin_position),
        ("LEGAL", &f.legal_name, &f.legal_email, &f.legal_phone, &f.legal_position),
    ];
    for (t, name, email, phone, pos) in &optional {
        if !name.trim().is_empty() && (!len_between(name, 2, 120) || !valid_email(email) || !valid_phone(phone.trim()) || pos.trim().chars().count() > 100) {
            return Err(AppError::flash(back, format!("{t}: enter a name, a valid email and a valid phone.")));
        }
    }
    for (t, name, _, phone, pos) in rows.iter().chain(optional.iter().filter(|r| !r.1.trim().is_empty())) {
        let who = crate::i18n::tr(match *t { "BILLING" => "Billing", "TECHNICAL" => "Technical", "ADMIN" => "Administration", _ => "Legal" });
        for (label, key, value) in [("Name", "billing_name", name), ("Position", "billing_position", pos), ("Mobile", "billing_phone", phone)] {
            crate::util::check_field(label, key, value).map_err(|m| AppError::flash(back, format!("{who} · {m}")))?;
        }
    }
    let mut tx = state.db.begin().await?;
    for (t, name, ..) in &optional {
        if name.trim().is_empty() {
            sqlx::query("DELETE FROM customer_contacts WHERE customer_id = $1 AND contact_type = $2::contact_type").bind(c.id).bind(*t).execute(&mut *tx).await?;
        }
    }
    let rows: Vec<_> = rows.into_iter().chain(optional.into_iter().filter(|r| !r.1.trim().is_empty())).collect();
    for (t, name, email, phone, pos) in rows {
        sqlx::query(
            "INSERT INTO customer_contacts (customer_id, contact_type, name, email, phone, position) VALUES ($1, $2::contact_type, $3, $4, NULLIF($5,''), NULLIF($6,''))
             ON CONFLICT (customer_id, contact_type) DO UPDATE SET name = EXCLUDED.name, email = EXCLUDED.email, phone = EXCLUDED.phone, position = EXCLUDED.position",
        )
        .bind(c.id)
        .bind(t)
        .bind(name.trim())
        .bind(email.trim().to_lowercase())
        .bind(phone.trim())
        .bind(pos.trim())
        .execute(&mut *tx)
        .await?;
    }
    audit(&mut *tx, Some(user.id), Some(&user.email), "contacts.updated", "customer", Some(c.id), None).await?;
    tx.commit().await?;
    Ok(redirect_ok(back, "Contacts updated."))
}

/// Customer replaces a rejected KYC document (or any document while verification is pending/rejected).
/// A rejected registration goes back into the verification queue.
pub async fn reupload_document(State(state): State<AppState>, Client(user): Client, Path(doc_id): Path<Uuid>, mp: Multipart) -> AppResult<Response> {
    let back = "/user/dashboard";
    let c = require_customer(&state, user.id).await?;
    let (doc_type, old_path, doc_status): (String, String, String) =
        sqlx::query_as("SELECT doc_type::text, storage_path, status::text FROM legal_documents WHERE id = $1 AND customer_id = $2")
            .bind(doc_id)
            .bind(c.id)
            .fetch_optional(&state.db)
            .await?
            .ok_or(AppError::NotFound)?;
    if doc_status != "REJECTED" && !matches!(c.status.as_str(), "PENDING_VERIFICATION" | "REJECTED") {
        return Err(AppError::flash(back, "This document is already accepted. Contact support to change it."));
    }
    let f = read_multipart(mp, back).await?;
    let Some(file) = f.file("file") else { return Err(AppError::flash(back, "Choose a file (JPG, PNG or PDF, max 10 MB).")) };
    crate::storage::validate(&file.file_name, &file.bytes).and_then(|k| crate::storage::check_doc_kind(&doc_type, k)).map_err(|m| AppError::flash(back, m))?;
    let stored = state.storage.save(user.id, file).await.map_err(|m| AppError::flash(back, m))?;
    let result: AppResult<()> = async {
        let mut tx = state.db.begin().await?;
        sqlx::query(
            "UPDATE legal_documents SET storage_path = $2, original_name = $3, mime_type = $4, file_size = $5, status = 'PENDING',
                    review_note = NULL, reviewed_by = NULL, reviewed_at = NULL, created_at = now() WHERE id = $1",
        )
        .bind(doc_id)
        .bind(&stored.path)
        .bind(clean_name(&file.file_name))
        .bind(stored.kind.mime())
        .bind(stored.size)
        .execute(&mut *tx)
        .await?;
        if c.status == "REJECTED" {
            sqlx::query("UPDATE customers SET status = 'PENDING_VERIFICATION' WHERE id = $1 AND status = 'REJECTED'").bind(c.id).execute(&mut *tx).await?;
        }
        sqlx::query(
            "INSERT INTO notifications (user_id, title, body, link)
             SELECT DISTINCT r.user_id, 'KYC document re-uploaded', $1, '/backend/customers/' || $2::text
             FROM user_roles r WHERE r.role IN ('direktur','cto','admin') AND account_enabled(r.user_id)",
        )
        .bind(format!("{} · {}", c.customer_code, doc_type.replace('_', " ")))
        .bind(c.id)
        .execute(&mut *tx)
        .await?;
        audit(&mut *tx, Some(user.id), Some(&user.email), "document.reupload", "legal_document", Some(doc_id), Some(serde_json::json!({ "doc_type": doc_type }))).await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    match result {
        Ok(()) => {
            state.storage.remove(&old_path).await;
            Ok(redirect_ok(back, "Document uploaded. Our team will review it again."))
        }
        Err(e) => {
            state.storage.remove(&stored.path).await;
            Err(e)
        }
    }
}

// ───────────── Orders ─────────────

#[derive(Serialize, sqlx::FromRow)]
struct ProductOption {
    id: Uuid,
    code: String,
    name: String,
    unit_price: i64,
    setup_fee: i64,
    #[sqlx(default)]
    service_line: Option<String>,
    location_need: String,
}

#[derive(Serialize, sqlx::FromRow)]
struct MyOrder {
    product_name: String,
    quantity: i32,
    billing_cycle: String,
    status: String,
    notes: Option<String>,
    review_note: Option<String>,
    doc_number: Option<String>,
    created_at: DateTime<Utc>,
    location: String,
    point_a: String,
    point_b: String,
    target: String,
}

#[derive(Deserialize)]
pub struct OrdersQuery {
    tab: Option<String>,
}

pub async fn orders(State(state): State<AppState>, headers: HeaderMap, Client(user): Client, Query(q): Query<OrdersQuery>) -> AppResult<Response> {
    let c = require_customer(&state, user.id).await?;
    // Show the customer's private price when one exists.
    let products: Vec<ProductOption> = sqlx::query_as(&format!(
        "SELECT p.id, p.code, p.name, COALESCE(cp.unit_price, p.unit_price) AS unit_price, COALESCE(cp.setup_fee, p.setup_fee) AS setup_fee, p.service_line::text AS service_line, {NEED} AS location_need
         FROM products p JOIN product_categories c ON c.id = p.category_id LEFT JOIN customer_prices cp ON cp.product_id = p.id AND cp.customer_id = $1
         WHERE p.is_active AND p.is_public AND p.charge_type = 'MONTHLY' ORDER BY p.name",
    ))
    .bind(c.id)
    .fetch_all(&state.db)
    .await?;
    let orders: Vec<MyOrder> = sqlx::query_as(
        "SELECT p.name AS product_name, o.quantity, o.billing_cycle::text AS billing_cycle, o.status, o.notes, o.review_note, d.doc_number, o.created_at, o.location, o.point_a, o.point_b, o.target
         FROM pre_orders o JOIN products p ON p.id = o.product_id LEFT JOIN billing_documents d ON d.id = o.quotation_id
         WHERE o.customer_id = $1 ORDER BY o.created_at DESC",
    )
    .bind(c.id)
    .fetch_all(&state.db)
    .await?;
    let verified = c.status == "VERIFIED";
    let categories: serde_json::Value = sqlx::query_scalar(&format!("SELECT COALESCE(jsonb_agg(jsonb_build_object('id', c.id, 'name', c.name, 'service_line', c.service_line::text, 'location_need', {NEED}) ORDER BY c.name), '[]'::jsonb) FROM product_categories c WHERE c.name NOT LIKE 'DEMO %' OR EXISTS (SELECT 1 FROM products p WHERE p.category_id = c.id)"))
        .fetch_one(&state.db)
        .await?;
    let inquiries: Vec<MyInquiry> = sqlx::query_as(
        "SELECT i.service_line::text AS service_line, i.need, i.location, i.target, i.status, i.review_note, d.doc_number, i.attachment_name, i.created_at
         FROM service_inquiries i LEFT JOIN billing_documents d ON d.id = i.quotation_id WHERE i.customer_id = $1 ORDER BY i.created_at DESC LIMIT 50",
    )
    .bind(c.id)
    .fetch_all(&state.db)
    .await?;
    let level: Option<String> = sqlx::query_scalar("SELECT customer_verification_level($1)").bind(c.id).fetch_one(&state.db).await?;
    // Same rule as the database guard (migration 0028): Wise Cloud & Network need Advanced Verification for newer customers.
    let needs_advanced: bool = sqlx::query_scalar("SELECT customer_type = 'ENT' AND created_at >= timestamptz '2026-12-22 00:00:00+07' AND customer_verification_level(id) <> 'ADVANCED' FROM customers WHERE id = $1")
        .bind(c.id)
        .fetch_one(&state.db)
        .await?;
    page(&state, &headers, Some(&user), "client/orders.html", context! { title => "Order Service", subtitle => "Catalogue & service inquiries", products, orders, verified, categories, interconnect_points => crate::settings::interconnect_list(&interconnect_setting(&state).await?), inquiries, level, needs_advanced, tab => if q.tab.as_deref() == Some("inquiry") { "inquiry" } else { "catalog" } }).await
}

async fn interconnect_setting(state: &AppState) -> AppResult<String> {
    Ok(crate::settings::CompanySettings::load(&state.db, &state.cfg).await?.interconnect_points)
}

#[derive(Serialize, sqlx::FromRow)]
pub struct MyInquiry {
    service_line: String,
    need: String,
    location: String,
    target: String,
    status: String,
    review_note: Option<String>,
    doc_number: Option<String>,
    attachment_name: Option<String>,
    created_at: DateTime<Utc>,
}

/// Service Inquiry (kanvas): kebutuhan di luar katalog dari pelanggan terdaftar; sales mendapat notifikasi + email.
pub async fn create_inquiry(State(state): State<AppState>, Client(user): Client, mp: Multipart) -> AppResult<Response> {
    let back = "/user/orders?tab=inquiry";
    let c = require_customer(&state, user.id).await?;
    if c.status != "VERIFIED" {
        return Err(AppError::flash(back, "Ordering opens once your account is verified."));
    }
    let f = read_multipart(mp, back).await?;
    let line = f.text("service_line");
    if !matches!(line.as_str(), "CLOUD" | "NETWORK" | "MANAGED") {
        return Err(AppError::flash(back, "Choose a service line."));
    }
    let need: String = f.text("need").trim().chars().take(2000).collect();
    if need.chars().count() < 10 {
        return Err(AppError::flash(back, "Describe what you need (at least 10 characters)."));
    }
    // Jenis layanan = kategori produk dari lini yang dipilih; lini tanpa kategori memakai kebutuhan bawaan lininya.
    let category: Option<Uuid> = Uuid::parse_str(&f.text("category_id")).ok();
    let need_kind: String = match category {
        Some(id) => sqlx::query_scalar(&format!("SELECT {NEED} FROM product_categories c WHERE c.id = $1 AND c.service_line::text = $2"))
            .bind(id)
            .bind(&line)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::flash(back, "Choose the service type."))?,
        None => {
            let has: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM product_categories WHERE service_line::text = $1)").bind(&line).fetch_one(&state.db).await?;
            if has {
                return Err(AppError::flash(back, "Choose the service type."));
            }
            default_need(&line).to_string()
        }
    };
    let site = read_site(&state, &f, &need_kind, back).await?;
    let stored = store_attachment(&state, user.id, &f, back).await?;
    let Site { location, coords, net_type, point_a, point_b, target, target_text } = site;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO service_inquiries (customer_id, created_by, service_line, need, location, target, attachment_path, attachment_mime, attachment_name, coords, net_type, point_b, point_a, category_id)
         VALUES ($1, $2, $3::service_line, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) RETURNING id",
    )
    .bind(c.id)
    .bind(user.id)
    .bind(&line)
    .bind(&need)
    .bind(&location)
    .bind(&target)
    .bind(stored.as_ref().map(|s| &s.0))
    .bind(stored.as_ref().map(|s| &s.1))
    .bind(stored.as_ref().map(|s| &s.2))
    .bind(&coords)
    .bind(&net_type)
    .bind(&point_b)
    .bind(&point_a)
    .bind(category)
    .fetch_one(&state.db)
    .await?;
    let name = c.company_name.clone().or(c.full_name.clone()).unwrap_or_else(|| c.customer_code.clone());
    let summary = format!("{name} · {}", need.chars().take(80).collect::<String>());
    // Sales: notifikasi di portal + email.
    let sales = sales_for(&state.db, c.id).await;
    for (uid, email) in &sales {
        sqlx::query("INSERT INTO notifications (user_id, title, body, link) VALUES ($1, 'New service inquiry', $2, '/backend/orders?tab=INQUIRY')").bind(uid).bind(&summary).execute(&state.db).await?;
        // Kanvas e-inquiry.
        let badge = crate::mail::line_badge(Some(&line));
        let dash = |v: &str| if v.trim().is_empty() { "-".to_string() } else { crate::mail::one_line(v) };
        let files = if stored.is_some() { "\n| Lampiran: 1 file" } else { "" };
        let point = |label: &str| {
            let mut out = String::new();
            if !coords.is_empty() { out.push_str(&format!("\n| {label}: {coords}")); }
            if !point_a.is_empty() { out.push_str(&format!("\n| Titik A / Point A: {point_a}")); }
            if !point_b.is_empty() { out.push_str(&format!("\n| Titik B / Point B: {point_b}")); }
            out
        };
        let (point_id, point_en) = (point("Titik koordinat"), point("Coordinates"));
        let body = format!(
            "@@ {badge}\n\n# Permintaan Layanan baru\n\n{} ({}) mengirim kebutuhan di luar katalog:\n\n\
             | Lini: {badge}\n| Kebutuhan: {}\n| Lokasi: {}{point_id}\n| Target Aktif: {}{files}\n\n[[Buka di Pesanan]] {}/backend/orders?tab=INQUIRY",
            crate::mail::one_line(&name),
            c.customer_code,
            dash(&need),
            dash(&location),
            dash(&target_text),
            state.cfg.app_url
        );
        let files_en = if stored.is_some() { "\n| Attachment: 1 file" } else { "" };
        let en = format!(
            "# New Service Inquiry\n\n{} ({}) sent a need outside the catalogue:\n\n\
             | Line: {badge}\n| Need: {}\n| Location: {}{point_en}\n| Target Active: {}{files_en}\n\n[[Open in Orders]] {}/backend/orders?tab=INQUIRY",
            crate::mail::one_line(&name),
            c.customer_code,
            dash(&need),
            dash(&location),
            dash(&target_text),
            state.cfg.app_url
        );
        let body = crate::mail::bilingual(&body, &en);
        let subject = crate::mail::bilingual(&format!("[Wise Zone] Permintaan Layanan baru · {}", crate::mail::one_line(&name)), &format!("[Wise Zone] New service inquiry · {}", crate::mail::one_line(&name)));
        let _ = crate::mail::deliver(&state, crate::mail::Outgoing { mailbox: None, to: email, subject: &subject, body, reply_to: None, attachment: None, actor: Some((user.id, &user.email)), priority: 9 }).await;
    }
    audit(&state.db, Some(user.id), Some(&user.email), "inquiry.created", "service_inquiry", Some(id), Some(serde_json::json!({ "line": line }))).await?;
    Ok(redirect_ok(back, "Inquiry sent. Our sales team will contact you."))
}

/// Penerima pemberitahuan penjualan: manajer akun pelanggan, Administrator, dan C-level.
/// Pelanggan tanpa manajer akun diberitahukan ke seluruh sales.
async fn sales_for(db: &sqlx::PgPool, customer: Uuid) -> Vec<(Uuid, String)> {
    sqlx::query_as(
        "SELECT u.id, u.email FROM users u, (SELECT account_manager_id AS am FROM customers WHERE id = $1) c
         WHERE u.staff_level IS NOT NULL AND account_enabled(u.id)
           AND (u.staff_level IN ('ADMINISTRATOR', 'CLEVEL') OR u.id = c.am OR (c.am IS NULL AND 'SALES' = ANY(u.divisions)))",
    )
    .bind(customer)
    .fetch_all(db)
    .await
    .unwrap_or_default()
}

/// Kebutuhan lokasi kategori `c`; kosong mengikuti lini.
pub const NEED: &str = "COALESCE(NULLIF(c.location_need, ''), CASE c.service_line::text WHEN 'NETWORK' THEN 'FIBER' WHEN 'MANAGED' THEN 'OPTIONAL' ELSE 'NONE' END)";

fn default_need(line: &str) -> &'static str {
    match line {
        "NETWORK" => "FIBER",
        "MANAGED" => "OPTIONAL",
        _ => "NONE",
    }
}

#[derive(Default)]
struct Site {
    location: String,
    coords: String,
    net_type: String,
    point_a: String,
    point_b: String,
    target: String,
    target_text: String,
}

/// Isian lokasi dan target aktif, dipakai permintaan layanan dan pesanan baru.
async fn read_site(state: &AppState, f: &crate::util::FormData, need: &str, back: &str) -> AppResult<Site> {
    let clip = |k: &str, n: usize| f.text(k).trim().chars().take(n).collect::<String>();
    let mut site = Site { target: clip("target", 100), ..Default::default() };
    let point = || async {
        let v = f.text("interconnect");
        if !crate::settings::interconnect_list(&interconnect_setting(state).await?).contains(&v) {
            return Err(AppError::flash(back, "Choose an interconnection point."));
        }
        Ok::<_, AppError>(v)
    };
    match need {
        // Bandwidth internet dan transit: titik A = titik interkoneksi, titik B = perangkat pelanggan.
        "BANDWIDTH" | "TRANSIT" => {
            site.net_type = need.to_string();
            site.point_a = point().await?;
            site.location = format!("Titik interkoneksi {}", site.point_a);
            site.point_b = clip("point_b", 160);
            if site.point_b.is_empty() {
                return Err(AppError::flash(back, "Fill in point B (your device)."));
            }
        }
        "FIBER" | "BACKHAUL" => {
            site.net_type = need.to_string();
            if need == "BACKHAUL" {
                site.point_a = point().await?;
            }
            site.location = clip("location", 300);
            if site.location.is_empty() {
                return Err(AppError::flash(back, "Fill in the service location."));
            }
            site.coords = match super::docs::parse_coords(&f.text("coords")) {
                Some((lat, lng)) => format!("{lat:.6}, {lng:.6}"),
                None => return Err(AppError::flash(back, "Coordinates must look like -6.208815, 106.829437 (latitude, longitude).")),
            };
        }
        "OPTIONAL" => site.location = clip("location", 300),
        _ => {}
    }
    // Target aktif berupa tanggal dari pemilih tanggal; dipakai di penawaran dan SOF.
    let date = match site.target.as_str() {
        "" => None,
        v => Some(chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").map_err(|_| AppError::flash(back, "Enter a valid target date."))?),
    };
    if date.is_some_and(|d| d < super::staff::local_today(state)) {
        return Err(AppError::flash(back, "The target date cannot be in the past."));
    }
    site.target_text = date.map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_default();
    Ok(site)
}

/// (path, mime, nama asli) lampiran yang tersimpan.
async fn store_attachment(state: &AppState, user: Uuid, f: &crate::util::FormData, back: &str) -> AppResult<Option<(String, String, String)>> {
    let Some(file) = f.file("attachment").filter(|u| !u.bytes.is_empty()) else { return Ok(None) };
    let st = state.storage.save(user, file).await.map_err(|m| AppError::flash(back, m))?;
    Ok(Some((st.path, st.kind.mime().to_string(), file.file_name.chars().take(160).collect())))
}

pub async fn create_order(State(state): State<AppState>, Client(user): Client, mp: Multipart) -> AppResult<Response> {
    let back = "/user/orders";
    let c = require_customer(&state, user.id).await?;
    let f = read_multipart(mp, back).await?;
    let product: Option<Uuid> = Uuid::parse_str(&f.text("product_id")).ok();
    let quantity: i32 = f.text("quantity").trim().parse().unwrap_or(0);
    let cycle = f.text("billing_cycle");
    let (Some(product), true) = (product, (1..=1000).contains(&quantity) && matches!(cycle.as_str(), "MONTHLY" | "QUARTERLY" | "ANNUALLY")) else {
        return Err(AppError::flash(back, "Choose a service and a quantity between 1 and 1000."));
    };
    // Isian lokasi mengikuti kategori produk yang dipesan.
    let need: String = sqlx::query_scalar(&format!("SELECT {NEED} FROM products p JOIN product_categories c ON c.id = p.category_id WHERE p.id = $1 AND p.is_active AND p.is_public AND p.charge_type = 'MONTHLY'"))
        .bind(product)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::flash(back, "That service is not available."))?;
    let site = read_site(&state, &f, &need, back).await?;
    let stored = store_attachment(&state, user.id, &f, back).await?;
    let notes: Option<String> = Some(f.text("notes").trim().chars().take(1000).collect()).filter(|n: &String| !n.is_empty());
    sqlx::query(
        "INSERT INTO pre_orders (customer_id, product_id, quantity, billing_cycle, notes, created_by, location, coords, net_type, point_a, point_b, target, attachment_path, attachment_mime, attachment_name)
         VALUES ($1, $2, $3, $4::billing_cycle, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
    )
    .bind(c.id)
    .bind(product)
    .bind(quantity)
    .bind(&cycle)
    .bind(notes)
    .bind(user.id)
    .bind(&site.location)
    .bind(&site.coords)
    .bind(&site.net_type)
    .bind(&site.point_a)
    .bind(&site.point_b)
    .bind(&site.target)
    .bind(stored.as_ref().map(|s| &s.0))
    .bind(stored.as_ref().map(|s| &s.1))
    .bind(stored.as_ref().map(|s| &s.2))
    .execute(&state.db)
    .await
    .map_err(|e| guard_to_flash(e.into(), back))?;
    // Sales: notifikasi di portal + email, sama seperti permintaan layanan.
    let (item, line): (String, String) = sqlx::query_as("SELECT name, service_line::text FROM products WHERE id = $1").bind(product).fetch_one(&state.db).await?;
    let name = c.company_name.clone().or(c.full_name.clone()).unwrap_or_else(|| c.customer_code.clone());
    let summary = format!("{name} · {item} × {quantity}");
    let badge = crate::mail::line_badge(Some(&line));
    let (cycle_id, cycle_en) = match cycle.as_str() {
        "QUARTERLY" => ("Triwulanan", "Quarterly"),
        "ANNUALLY" => ("Tahunan", "Annually"),
        _ => ("Bulanan", "Monthly"),
    };
    // Baris yang kosong tidak ikut dicetak.
    let rows = |labels: [&str; 4]| {
        let location = if site.point_a.is_empty() { site.location.as_str() } else if site.location.starts_with("Titik interkoneksi ") { "" } else { site.location.as_str() };
        let target = if site.target_text.is_empty() { String::new() } else { crate::mail::one_line(&site.target_text) };
        [(labels[0], crate::mail::one_line(location)), (labels[1], site.coords.clone()), (labels[2], site.point_a.clone()), (labels[3], site.point_b.clone())]
            .into_iter()
            .chain([("Target", target)])
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(k, v)| format!("\n| {k}: {v}"))
            .collect::<String>()
    };
    let (files_id, files_en) = if stored.is_some() { ("\n| Lampiran: 1 file", "\n| Attachment: 1 file") } else { ("", "") };
    let body = format!(
        "@@ {badge}\n\n# Pesanan baru\n\n{} ({}) memesan layanan dari katalog:\n\n| Layanan: {}\n| Jumlah: {quantity}\n| Siklus tagihan: {cycle_id}{}{files_id}\n\n[[Buka di Pesanan]] {}/backend/orders",
        crate::mail::one_line(&name),
        c.customer_code,
        crate::mail::one_line(&item),
        rows(["Lokasi", "Titik koordinat", "Titik A", "Titik B"]),
        state.cfg.app_url
    );
    let en = format!(
        "# New Order\n\n{} ({}) ordered a service from the catalogue:\n\n| Service: {}\n| Quantity: {quantity}\n| Billing cycle: {cycle_en}{}{files_en}\n\n[[Open in Orders]] {}/backend/orders",
        crate::mail::one_line(&name),
        c.customer_code,
        crate::mail::one_line(&item),
        rows(["Location", "Coordinates", "Point A", "Point B"]),
        state.cfg.app_url
    );
    let body = crate::mail::bilingual(&body, &en);
    let subject = crate::mail::bilingual(&format!("[Wise Zone] Pesanan baru · {}", crate::mail::one_line(&name)), &format!("[Wise Zone] New order · {}", crate::mail::one_line(&name)));
    for (uid, email) in sales_for(&state.db, c.id).await {
        sqlx::query("INSERT INTO notifications (user_id, title, body, link) VALUES ($1, 'New order', $2, '/backend/orders')").bind(uid).bind(&summary).execute(&state.db).await?;
        let _ = crate::mail::deliver(&state, crate::mail::Outgoing { mailbox: None, to: &email, subject: &subject, body: body.clone(), reply_to: None, attachment: None, actor: Some((user.id, &user.email)), priority: 9 }).await;
    }
    Ok(redirect_ok(back, "Order submitted. We'll review it and send a quotation."))
}

// ───────────── Contracts ─────────────

pub async fn contracts(State(state): State<AppState>, headers: HeaderMap, Client(user): Client) -> AppResult<Response> {
    let c = require_customer(&state, user.id).await?;
    let rows: Vec<ContractRow> = sqlx::query_as(&format!("{CONTRACT_SELECT} WHERE k.customer_id = $1 ORDER BY k.created_at DESC")).bind(c.id).fetch_all(&state.db).await?;
    let docs = super::docs::client_docs(&state, c.id).await?;
    page(&state, &headers, Some(&user), "client/contracts.html", context! { title => "Contracts", subtitle => "Service documents & agreements", rows, docs }).await
}

pub async fn contract_view(State(state): State<AppState>, headers: HeaderMap, Client(user): Client, Path(id): Path<Uuid>) -> AppResult<Response> {
    contract_viewer(&state, &headers, &user, id, "/user/contracts").await
}

// ───────────── Billing ─────────────

const RELEASED: &str = "d.status IN ('APPROVED','SENT','PAID')";

#[derive(Deserialize)]
pub struct BillingTab {
    tab: Option<String>,
}

pub async fn billing(State(state): State<AppState>, headers: HeaderMap, Client(user): Client, Query(q): Query<BillingTab>) -> AppResult<Response> {
    let c = require_customer(&state, user.id).await?;
    let all: Vec<BillingDoc> =
        sqlx::query_as(&format!("{DOC_SELECT} WHERE d.customer_id = $1 AND {RELEASED} ORDER BY d.created_at DESC")).bind(c.id).fetch_all(&state.db).await?;
    let is_unpaid = |d: &BillingDoc| d.doc_type == "INV" && d.status != "PAID" && d.status != "CANCELLED";
    let unpaid: Vec<&BillingDoc> = all.iter().filter(|d| is_unpaid(d)).collect();
    let outstanding: i64 = unpaid.iter().map(|d| d.total).sum();
    let unpaid_count = unpaid.len();
    let next_due = unpaid.iter().filter_map(|d| d.due_date).min();
    let paid_count = all.iter().filter(|d| d.doc_type == "INV" && d.status == "PAID").count();
    let quote_count = all.iter().filter(|d| d.doc_type == "QUO").count();
    let all_count = all.len();
    let tab = match q.tab.as_deref() {
        Some(t @ ("unpaid" | "paid" | "quotes" | "all")) => t.to_string(),
        _ if unpaid_count > 0 => "unpaid".into(),
        _ => "all".into(),
    };
    let docs: Vec<BillingDoc> = all
        .into_iter()
        .filter(|d| match tab.as_str() {
            "unpaid" => is_unpaid(d),
            "paid" => d.doc_type == "INV" && d.status == "PAID",
            "quotes" => d.doc_type == "QUO",
            _ => true,
        })
        .collect();
    let labels: Vec<&str> = docs.iter().map(|d| doc_label(&d.doc_type)).collect();
    page(
        &state,
        &headers,
        Some(&user),
        "client/billing.html",
        context! { title => "Billing", subtitle => "Invoices & documents", docs, labels, outstanding, unpaid_count, next_due, paid_count, quote_count, all_count, tab },
    )
    .await
}

async fn my_doc(state: &AppState, user_id: Uuid, id: Uuid) -> AppResult<BillingDoc> {
    let c = require_customer(state, user_id).await?;
    sqlx::query_as(&format!("{DOC_SELECT} WHERE d.id = $1 AND d.customer_id = $2 AND {RELEASED}"))
        .bind(id)
        .bind(c.id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn billing_doc(State(state): State<AppState>, headers: HeaderMap, Client(user): Client, Path(id): Path<Uuid>) -> AppResult<Response> {
    let doc = my_doc(&state, user.id, id).await?;
    let items = doc_items(&state.db, id).await?;
    let attachments = doc_attachments(&state.db, id).await?;
    let label = doc_label(&doc.doc_type);
    let can_upload = doc.status != "CANCELLED";
    let payment = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?.payment_lines(doc.customer_type == "ENT");
    let has_work = items.iter().any(|i| i.line_kind == "JASA");
    let options = super::docs::payment_options(&state, doc.id, doc.service_line.as_deref(), doc.dp70_allowed).await?;
    let me_name = user.full_name.clone();
    let tax = tax_invoice(&state.db, id).await?;
    page(
        &state,
        &headers,
        Some(&user),
        "billing_doc.html",
        context! { title => doc.doc_number.clone().unwrap_or_else(|| label.to_string()), subtitle => format!("{} {} · {}", doc.customer_name, doc.customer_code.clone().unwrap_or_default(), doc.issue_date.format("%d/%m/%Y")), doc, items, attachments, label, can_upload, back => "/user/billing", staff => false, payment, has_work, options, me_name, tax },
    )
    .await
}

pub async fn upload_attachment(State(state): State<AppState>, Client(user): Client, Path(id): Path<Uuid>, mp: Multipart) -> AppResult<Response> {
    let back = format!("/user/billing/{id}");
    let doc = my_doc(&state, user.id, id).await?;
    let f = read_multipart(mp, &back).await?;
    let kind = f.text("kind");
    if !matches!(kind.as_str(), "PROOF_OF_TRANSFER" | "PPH23_CERTIFICATE" | "SIGNED_DOCUMENT") {
        return Err(AppError::flash(back, "Choose what you are uploading."));
    }
    let Some(file) = f.file("file") else { return Err(AppError::flash(back, "Choose a file (JPG, PNG or PDF, max 10 MB).")) };
    let stored = state.storage.save(user.id, file).await.map_err(|m| AppError::flash(&back, m))?;
    let res = sqlx::query(
        "INSERT INTO billing_attachments (document_id, customer_id, kind, storage_path, original_name, mime_type, file_size, uploaded_by)
         VALUES ($1, $2, $3::payment_kind, $4, $5, $6, $7, $8)",
    )
    .bind(doc.id)
    .bind(doc.customer_id)
    .bind(&kind)
    .bind(&stored.path)
    .bind(clean_name(&file.file_name))
    .bind(stored.kind.mime())
    .bind(stored.size)
    .bind(user.id)
    .execute(&state.db)
    .await;
    if let Err(e) = res {
        state.storage.remove(&stored.path).await;
        return Err(e.into());
    }
    Ok(redirect_ok(&back, "Uploaded. Our finance team will verify it."))
}

// ───────────── Tickets ─────────────

pub async fn tickets(State(state): State<AppState>, headers: HeaderMap, Client(user): Client) -> AppResult<Response> {
    let c = require_customer(&state, user.id).await?;
    let rows: Vec<Ticket> = sqlx::query_as(&format!("{TICKET_SELECT} WHERE t.customer_id = $1 ORDER BY t.created_at DESC")).bind(c.id).fetch_all(&state.db).await?;
    let labels: Vec<&str> = rows.iter().map(|t| ticket_category_label(&t.category)).collect();
    page(
        &state,
        &headers,
        Some(&user),
        "client/tickets.html",
        context! { title => "Support Tickets", subtitle => "Support, data center visits & goods in/out", rows, labels, verified => c.status == "VERIFIED" },
    )
    .await
}

#[derive(Deserialize)]
pub struct TicketNewQuery {
    service: Option<Uuid>,
}

pub async fn ticket_new(State(state): State<AppState>, headers: HeaderMap, Client(user): Client, Query(q): Query<TicketNewQuery>) -> AppResult<Response> {
    let c = require_customer(&state, user.id).await?;
    let fields: Vec<(&str, Vec<(&str, &str)>)> = TICKET_FIELDS.iter().map(|(cat, keys)| (*cat, keys.iter().map(|k| (*k, field_label(k))).collect())).collect();
    let services = linkable_services(&state, c.id).await?;
    page(
        &state,
        &headers,
        Some(&user),
        "client/ticket_new.html",
        context! { title => "New Ticket", subtitle => "Support & data center operations", fields, services, preselect => q.service, verified => c.status == "VERIFIED" },
    )
    .await
}

pub async fn ticket_create(State(state): State<AppState>, Client(user): Client, mp: Multipart) -> AppResult<Response> {
    let back = "/user/tickets/new";
    let c = require_customer(&state, user.id).await?;
    let f = read_multipart(mp, back).await?;
    let category = f.text("category");
    if !matches!(category.as_str(), "GENERAL" | "TECHNICAL" | "VISIT_DC" | "GOODS_IN" | "GOODS_OUT" | "REACTIVATION" | "BILLING") {
        return Err(AppError::flash(back, "Choose a category."));
    }
    let subject = f.text("subject");
    if !len_between(&subject, 3, 200) {
        return Err(AppError::flash(back, "Subject is required (3–200 characters)."));
    }
    let description = f.opt("description").map(|d| d.chars().take(4000).collect::<String>());
    let keys = TICKET_FIELDS.iter().find(|(c, _)| *c == category).map(|(_, k)| *k).unwrap_or(&[]);
    let mut details = serde_json::Map::new();
    for k in keys {
        let v = f.text(&format!("d_{k}"));
        if v.is_empty() {
            return Err(AppError::flash(back, "Please complete all fields for this category."));
        }
        details.insert((*k).to_string(), serde_json::Value::String(v.chars().take(1000).collect()));
    }
    let service_id = match f.text("service_id").as_str() {
        "" => None,
        v => {
            let id = Uuid::parse_str(v).map_err(|_| AppError::flash(back, "Choose one of your active services."))?;
            if !linkable_services(&state, c.id).await?.iter().any(|(sid, _, _)| *sid == id) {
                return Err(AppError::flash(back, "Choose one of your active services."));
            }
            Some(id)
        }
    };
    let priority = match f.text("priority").as_str() {
        p @ ("LOW" | "NORMAL" | "HIGH" | "URGENT") => p.to_string(),
        _ => "NORMAL".to_string(),
    };
    let file = f.file("file");
    if category == "GOODS_OUT" && file.is_none() {
        return Err(AppError::flash(back, "Goods Out requires an authorization letter."));
    }
    let stored = match file {
        Some(file) => Some(state.storage.save(user.id, file).await.map_err(|m| AppError::flash(back, m))?),
        None => None,
    };
    let res: Result<String, sqlx::Error> = sqlx::query_scalar(
        "INSERT INTO tickets (customer_id, created_by, category, subject, description, details, attachment_path, attachment_mime, service_id, priority)
         VALUES ($1, $2, $3::ticket_category, $4, $5, $6, $7, $8, $9, $10) RETURNING ticket_no",
    )
    .bind(c.id)
    .bind(user.id)
    .bind(&category)
    .bind(&subject)
    .bind(description)
    .bind(serde_json::Value::Object(details))
    .bind(stored.as_ref().map(|s| s.path.clone()))
    .bind(stored.as_ref().map(|s| s.kind.mime()))
    .bind(service_id)
    .bind(&priority)
    .fetch_one(&state.db)
    .await;
    match res {
        Ok(no) => Ok(redirect_ok("/user/tickets", &format!("Ticket {no} opened."))),
        Err(e) => {
            if let Some(s) = &stored {
                state.storage.remove(&s.path).await;
            }
            Err(guard_to_flash(e.into(), back))
        }
    }
}

/// Services a ticket can be linked to: the customer's running (active or suspended) services.
async fn linkable_services(state: &AppState, customer_id: Uuid) -> AppResult<Vec<(Uuid, String, String)>> {
    Ok(sqlx::query_as("SELECT id, service_code, service_name FROM user_services WHERE customer_id = $1 AND status IN ('ACTIVE', 'SUSPENDED') ORDER BY service_code")
        .bind(customer_id)
        .fetch_all(&state.db)
        .await?)
}

async fn my_ticket(state: &AppState, user_id: Uuid, id: Uuid) -> AppResult<Ticket> {
    let c = require_customer(state, user_id).await?;
    sqlx::query_as(&format!("{TICKET_SELECT} WHERE t.id = $1 AND t.customer_id = $2")).bind(id).bind(c.id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)
}

pub async fn ticket_view(State(state): State<AppState>, headers: HeaderMap, Client(user): Client, Path(id): Path<Uuid>) -> AppResult<Response> {
    let t = my_ticket(&state, user.id, id).await?;
    let messages = ticket_messages(&state.db, id).await?;
    let details = detail_rows(&t.details);
    let category = ticket_category_label(&t.category);
    page(
        &state,
        &headers,
        Some(&user),
        "ticket_view.html",
        context! { title => format!("{} · {}", t.ticket_no.clone().unwrap_or_default(), t.subject), ticket => t, messages, details, category, staff => false, back => "/user/tickets" },
    )
    .await
}

pub async fn ticket_reply(State(state): State<AppState>, Client(user): Client, Path(id): Path<Uuid>, mp: Multipart) -> AppResult<Response> {
    let back = format!("/user/tickets/{id}");
    my_ticket(&state, user.id, id).await?;
    let f = read_multipart(mp, &back).await?;
    post_reply(&state, id, &user, &f.text("body"), f.file("file"), &back).await?;
    Ok(redirect_ok(&back, "Reply sent."))
}

// ───────────── Network & announcements ─────────────

pub async fn network(State(state): State<AppState>, headers: HeaderMap, Client(user): Client) -> AppResult<Response> {
    let c = require_customer(&state, user.id).await?;
    let rows: Vec<MonitorRow> = sqlx::query_as(&format!(
        "{MONITOR_SELECT} WHERE m.is_active AND EXISTS (SELECT 1 FROM monitor_assignments a WHERE a.monitor_id = m.id AND a.customer_id = $1) ORDER BY m.name"
    ))
    .bind(c.id)
    .fetch_all(&state.db)
    .await?;
    let monitors = build_monitor_views(&state.db, rows).await?;
    let down = monitors.iter().filter(|m| m.status == "DOWN").count();
    page(
        &state,
        &headers,
        Some(&user),
        "client/network.html",
        context! { title => "Network Status", subtitle => "Availability & latency · refreshes every 30s", monitors, down, refresh => 30 },
    )
    .await
}

#[derive(Serialize, sqlx::FromRow)]
pub struct AnnouncementRow {
    pub id: Uuid,
    pub title: String,
    pub body: String,
    pub category: String,
    pub is_published: bool,
    pub created_at: DateTime<Utc>,
    #[sqlx(skip)]
    pub files: Vec<AnnouncementFile>,
}

#[derive(Serialize, sqlx::FromRow, Clone)]
pub struct AnnouncementFile {
    pub id: Uuid,
    pub announcement_id: Uuid,
    pub original_name: String,
    pub mime_type: String,
    pub file_size: i64,
}

/// Fills in the attachments of each announcement.
pub async fn with_files(db: &sqlx::PgPool, mut rows: Vec<AnnouncementRow>) -> AppResult<Vec<AnnouncementRow>> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let files: Vec<AnnouncementFile> = sqlx::query_as(
        "SELECT id, announcement_id, original_name, mime_type, file_size FROM announcement_files WHERE announcement_id = ANY($1) ORDER BY created_at",
    )
    .bind(&ids)
    .fetch_all(db)
    .await?;
    for r in rows.iter_mut() {
        r.files = files.iter().filter(|f| f.announcement_id == r.id).cloned().collect();
    }
    Ok(rows)
}

pub async fn announcements(State(state): State<AppState>, headers: HeaderMap, Client(user): Client) -> AppResult<Response> {
    let rows: Vec<AnnouncementRow> = sqlx::query_as(
        "SELECT id, title, body, category::text AS category, is_published, created_at FROM announcements WHERE is_published ORDER BY created_at DESC LIMIT 200",
    )
    .fetch_all(&state.db)
    .await?;
    let rows = with_files(&state.db, rows).await?;
    page(&state, &headers, Some(&user), "client/announcements.html", context! { title => "Announcements", subtitle => "Official updates from Wise Zone", rows }).await
}

/// Verifikasi Lanjutan dari portal pelanggan (kanvas "c-verify"): akta pendirian, akta perubahan terakhir
/// (atau "tidak ada"), SK Kemenkumham, NIB. Dokumen masuk sebagai PENDING untuk direview staf.
#[derive(Serialize, sqlx::FromRow)]
struct VerifyData {
    company_name: Option<String>,
    customer_code: String,
    akta_pendirian_no: Option<String>,
    akta_pendirian_date: Option<chrono::NaiveDate>,
    akta_pendirian_notary: Option<String>,
    no_akta_perubahan: bool,
    akta_perubahan_no: Option<String>,
    akta_perubahan_date: Option<chrono::NaiveDate>,
    akta_perubahan_notary: Option<String>,
    kemenkumham_sk: Option<String>,
    kemenkumham_sk_date: Option<chrono::NaiveDate>,
    nib_number: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
struct VerifyDoc {
    doc_type: String,
    original_name: String,
    file_size: i64,
    status: String,
    review_note: Option<String>,
    created_at: DateTime<Utc>,
}

/// Advanced verification (ENT): deed, amendment, Kemenkumham SK and NIB.
pub async fn verification_page(State(state): State<AppState>, headers: HeaderMap, Client(user): Client) -> AppResult<Response> {
    let c = require_customer(&state, user.id).await?;
    if c.customer_type != "ENT" {
        return Err(AppError::flash("/user/dashboard", "Advanced verification is only for business accounts."));
    }
    let data: VerifyData = sqlx::query_as(
        "SELECT company_name, customer_code, akta_pendirian_no, akta_pendirian_date, akta_pendirian_notary, COALESCE(no_akta_perubahan, false) AS no_akta_perubahan,
                akta_perubahan_no, akta_perubahan_date, akta_perubahan_notary, kemenkumham_sk, kemenkumham_sk_date, nib_number
         FROM customers WHERE id = $1",
    )
    .bind(c.id)
    .fetch_one(&state.db)
    .await?;
    // Latest upload per document type.
    let docs: Vec<VerifyDoc> = sqlx::query_as(
        "SELECT DISTINCT ON (doc_type) doc_type::text AS doc_type, original_name, file_size, status::text AS status, review_note, created_at
         FROM legal_documents WHERE customer_id = $1 AND doc_type::text IN ('AKTA','AKTA_PERUBAHAN','SK_KEMENKUMHAM','NIB')
         ORDER BY doc_type, created_at DESC",
    )
    .bind(c.id)
    .fetch_all(&state.db)
    .await?;
    // Berkas draf belum dikirim menggantikan unggahan lama jenis yang sama di tampilan.
    let drafts: Vec<VerifyDoc> = sqlx::query_as(
        "SELECT doc_type, original_name, file_size, 'DRAFT'::text AS status, NULL::text AS review_note, created_at FROM verification_drafts WHERE customer_id = $1",
    )
    .bind(c.id)
    .fetch_all(&state.db)
    .await?;
    let mut docs = docs;
    docs.retain(|d| !drafts.iter().any(|x| x.doc_type == d.doc_type));
    docs.extend(drafts);
    let level: Option<String> = sqlx::query_scalar("SELECT customer_verification_level($1)").bind(c.id).fetch_one(&state.db).await?;
    let pending = docs.iter().any(|d| d.status == "PENDING");
    let sent_at = docs.iter().filter(|d| d.status == "PENDING").map(|d| d.created_at).max();
    page(
        &state,
        &headers,
        Some(&user),
        "client/verification.html",
        context! { title => "Advanced Verification", subtitle => format!("{} · Wise Zone", c.customer_code), data, docs, level, pending, sent_at },
    )
    .await
}

pub async fn advanced_verification(State(state): State<AppState>, Client(user): Client, mp: Multipart) -> AppResult<Response> {
    let back = "/user/verification";
    let c = require_customer(&state, user.id).await?;
    let f = read_multipart(mp, back).await?;
    let no_amend = f.opt("no_akta_perubahan").is_some();
    let draft = f.opt("draft").is_some();
    let locked: bool = sqlx::query_scalar(
        "SELECT customer_verification_level($1) = 'ADVANCED' OR EXISTS (SELECT 1 FROM legal_documents WHERE customer_id = $1 AND status = 'PENDING' AND doc_type::text IN ('AKTA','AKTA_PERUBAHAN','SK_KEMENKUMHAM','NIB'))",
    )
    .bind(c.id)
    .fetch_one(&state.db)
    .await?;
    if draft && locked {
        return Err(AppError::flash(back, "The documents are already under review or approved."));
    }
    // Berkas draf (jenis, path, nama, mime, ukuran) ikut terkirim bila tidak diunggah ulang.
    let drafts: Vec<(String, String, String, String, i64)> =
        sqlx::query_as("SELECT doc_type, storage_path, original_name, mime_type, file_size FROM verification_drafts WHERE customer_id = $1").bind(c.id).fetch_all(&state.db).await?;
    let mut files: Vec<(&str, &crate::storage::Upload)> = Vec::new();
    for (field, prefix) in [("AKTA", Some("akta_pendirian")), ("AKTA_PERUBAHAN", Some("akta_perubahan")), ("SK_KEMENKUMHAM", None), ("NIB", None)] {
        if field == "AKTA_PERUBAHAN" && no_amend {
            continue;
        }
        if let Some(file) = f.file(field) {
            if let Some(p) = prefix.filter(|_| !draft) {
                if f.opt(&format!("{p}_no")).is_none() || f.date(&format!("{p}_date")).is_none() || f.opt(&format!("{p}_notary")).is_none() {
                    return Err(AppError::flash(back, "Fill in the deed number, date and notary for each deed you upload."));
                }
            }
            crate::storage::validate(&file.file_name, &file.bytes).and_then(|k| crate::storage::check_doc_kind(field, k)).map_err(|m| AppError::flash(back, m))?;
            files.push((field, file));
        }
    }
    if !draft {
        for (field, prefix) in [("AKTA", "akta_pendirian"), ("AKTA_PERUBAHAN", "akta_perubahan")] {
            let from_draft = !(field == "AKTA_PERUBAHAN" && no_amend) && drafts.iter().any(|d| d.0 == field);
            if from_draft && (f.opt(&format!("{prefix}_no")).is_none() || f.date(&format!("{prefix}_date")).is_none() || f.opt(&format!("{prefix}_notary")).is_none()) {
                return Err(AppError::flash(back, "Fill in the deed number, date and notary for each deed you upload."));
            }
        }
    }
    if !draft && files.is_empty() && drafts.is_empty() && !no_amend {
        return Err(AppError::flash(back, "Choose at least one document."));
    }
    if !draft {
        for (label, key) in [("Notary Name", "akta_pendirian_notary"), ("Notary Name", "akta_perubahan_notary"), ("NIB Number", "nib_number")] {
            if !(no_amend && key == "akta_perubahan_notary") {
                crate::util::check_field(label, key, &f.text(key)).map_err(|m| AppError::flash(back, m))?;
            }
        }
        let today = chrono::Utc::now().date_naive();
        if ["akta_pendirian_date", "akta_perubahan_date", "kemenkumham_sk_date"].iter().any(|k| f.date(k).is_some_and(|d| d > today)) {
            return Err(AppError::flash(back, "The date cannot be in the future."));
        }
    }
    let mut saved = Vec::new();
    for (field, file) in &files {
        let st = state.storage.save(user.id, file).await.map_err(|m| AppError::flash(back, m))?;
        saved.push((*field, st, clean_name(&file.file_name)));
    }
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "UPDATE customers SET
            akta_pendirian_no = COALESCE($2, akta_pendirian_no), akta_pendirian_date = COALESCE($3, akta_pendirian_date), akta_pendirian_notary = COALESCE($4, akta_pendirian_notary),
            no_akta_perubahan = $5,
            akta_perubahan_no = COALESCE($6, akta_perubahan_no), akta_perubahan_date = COALESCE($7, akta_perubahan_date), akta_perubahan_notary = COALESCE($8, akta_perubahan_notary),
            kemenkumham_sk = COALESCE($9, kemenkumham_sk), kemenkumham_sk_date = COALESCE($10, kemenkumham_sk_date), nib_number = COALESCE($11, nib_number)
         WHERE id = $1",
    )
    .bind(c.id)
    .bind(f.opt("akta_pendirian_no"))
    .bind(f.date("akta_pendirian_date"))
    .bind(f.opt("akta_pendirian_notary"))
    .bind(no_amend)
    .bind(f.opt("akta_perubahan_no"))
    .bind(f.date("akta_perubahan_date"))
    .bind(f.opt("akta_perubahan_notary"))
    .bind(f.opt("kemenkumham_sk"))
    .bind(f.date("kemenkumham_sk_date"))
    .bind(f.opt("nib_number"))
    .execute(&mut *tx)
    .await?;
    let mut replaced = Vec::new();
    if draft {
        for (field, st, name) in &saved {
            replaced.extend(drafts.iter().filter(|d| d.0 == *field).map(|d| d.1.clone()));
            sqlx::query(
                "INSERT INTO verification_drafts (customer_id, doc_type, storage_path, original_name, mime_type, file_size) VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (customer_id, doc_type) DO UPDATE SET storage_path = $3, original_name = $4, mime_type = $5, file_size = $6, created_at = now()",
            )
            .bind(c.id)
            .bind(*field)
            .bind(&st.path)
            .bind(name)
            .bind(st.kind.mime())
            .bind(st.size)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        for path in replaced {
            state.storage.remove(&path).await;
        }
        return Ok(redirect_ok(back, "Draft saved. It is not sent yet."));
    }
    let mut sending: Vec<(String, String, String, String, i64)> =
        saved.iter().map(|(field, st, name)| (field.to_string(), st.path.clone(), name.clone(), st.kind.mime().to_string(), st.size)).collect();
    for d in &drafts {
        if sending.iter().any(|x| x.0 == d.0) || (d.0 == "AKTA_PERUBAHAN" && no_amend) {
            replaced.push(d.1.clone());
        } else {
            sending.push(d.clone());
        }
    }
    for (field, path, name, mime, size) in &sending {
        sqlx::query("INSERT INTO legal_documents (customer_id, doc_type, storage_path, original_name, mime_type, file_size) VALUES ($1, $2::legal_doc_type, $3, $4, $5, $6)")
            .bind(c.id)
            .bind(field)
            .bind(path)
            .bind(name)
            .bind(mime)
            .bind(size)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("DELETE FROM verification_drafts WHERE customer_id = $1").bind(c.id).execute(&mut *tx).await?;
    sqlx::query(
        "INSERT INTO notifications (user_id, title, body, link)
         SELECT DISTINCT r.user_id, 'Advanced verification submitted', $1, '/backend/customers/' || $2::text
         FROM user_roles r WHERE r.role IN ('direktur','cto','admin') AND account_enabled(r.user_id)",
    )
    .bind(c.customer_code.clone())
    .bind(c.id)
    .execute(&mut *tx)
    .await?;
    audit(&mut *tx, Some(user.id), Some(&user.email), "customer.advanced_verification", "customer", Some(c.id), Some(serde_json::json!({ "documents": sending.len() }))).await?;
    tx.commit().await?;
    for path in replaced {
        state.storage.remove(&path).await;
    }
    Ok(redirect_ok(back, "Documents sent. Our team will review them."))
}

// ───────────── My Services ─────────────

#[derive(Serialize, sqlx::FromRow)]
struct MyService {
    id: Uuid,
    service_code: String,
    service_name: String,
    status: String,
    service_line: String,
    billing_cycle: String,
    unit_price: i64,
    activated_at: Option<DateTime<Utc>>,
    rack: Option<String>,
    u_position: Option<String>,
    ip_addresses: Option<String>,
    vlan: Option<String>,
    next_invoice_date: Option<chrono::NaiveDate>,
    contract_end: Option<chrono::NaiveDate>,
    quotation_id: Option<Uuid>,
    trial_until: Option<chrono::NaiveDate>,
}

const MY_SERVICE_SELECT: &str = "SELECT s.id, s.service_code, s.service_name, s.status::text AS status, s.service_line::text AS service_line,
    s.billing_cycle::text AS billing_cycle, s.unit_price, s.activated_at, s.rack, s.u_position, s.ip_addresses, s.vlan,
    s.next_invoice_date, s.contract_end, s.quotation_id,
    (SELECT (d.data->>'trial_until')::date FROM service_docs d WHERE d.quotation_id = s.quotation_id AND d.quotation_id IS NOT NULL
       AND d.doc_kind = 'BAA' AND d.status = 'SIGNED' AND d.data->>'trial_until' <> ''
       AND NOT EXISTS (SELECT 1 FROM service_docs b WHERE b.parent_id = d.parent_id AND b.doc_kind = 'BAST' AND b.status = 'SIGNED') LIMIT 1) AS trial_until
    FROM user_services s";

#[derive(Deserialize)]
pub struct LineTab {
    line: Option<String>,
}

pub async fn services(State(state): State<AppState>, headers: HeaderMap, Client(user): Client, Query(q): Query<LineTab>) -> AppResult<Response> {
    let c = require_customer(&state, user.id).await?;
    let all: Vec<MyService> = sqlx::query_as(&format!("{MY_SERVICE_SELECT} WHERE s.customer_id = $1 ORDER BY (s.status = 'TERMINATED'), s.created_at DESC"))
        .bind(c.id)
        .fetch_all(&state.db)
        .await?;
    let total = all.len();
    let line = match q.line.as_deref() {
        Some(l @ ("CLOUD" | "NETWORK" | "MANAGED")) => l.to_string(),
        _ => String::new(),
    };
    let rows: Vec<MyService> = all.into_iter().filter(|s| line.is_empty() || s.service_line == line).collect();
    let today = Utc::now().date_naive();
    page(
        &state,
        &headers,
        Some(&user),
        "client/services.html",
        context! { title => "My Services", subtitle => format!("{} · Wise Zone", c.customer_code), rows, total, line, today },
    )
    .await
}

#[derive(Serialize, sqlx::FromRow)]
struct SvcDocLink {
    href: String,
    number: String,
    kind: String,
    when: Option<DateTime<Utc>>,
}

#[derive(Serialize, sqlx::FromRow)]
struct SvcInvoice {
    id: Uuid,
    doc_number: Option<String>,
    status: String,
    total: i64,
    due_date: Option<chrono::NaiveDate>,
}

pub async fn service_view(State(state): State<AppState>, headers: HeaderMap, Client(user): Client, Path(id): Path<Uuid>) -> AppResult<Response> {
    let c = require_customer(&state, user.id).await?;
    let s: MyService = sqlx::query_as(&format!("{MY_SERVICE_SELECT} WHERE s.id = $1 AND s.customer_id = $2"))
        .bind(id)
        .bind(c.id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::flash("/user/services", "Service not found."))?;
    let docs: Vec<SvcDocLink> = sqlx::query_as(
        "SELECT '/user/billing/' || d.id AS href, d.doc_number AS number, 'QUO' AS kind, d.created_at AS when
           FROM billing_documents d WHERE d.id = $1 AND d.doc_number IS NOT NULL
         UNION ALL
         SELECT '/user/docs/' || x.id, x.doc_number, x.doc_kind::text, x.created_at
           FROM service_docs x WHERE x.customer_id = $2 AND x.status NOT IN ('CANCELLED','DRAFT','PENDING_APPROVAL') AND x.doc_kind <> 'BA'
            AND x.doc_number IS NOT NULL AND (x.quotation_id = $1 OR x.doc_kind = 'PKS')
         ORDER BY 4",
    )
    .bind(s.quotation_id)
    .bind(c.id)
    .fetch_all(&state.db)
    .await?;
    let invoices: Vec<SvcInvoice> = sqlx::query_as(
        "SELECT DISTINCT d.id, d.doc_number, d.status::text AS status, d.total, d.due_date, d.created_at
           FROM billing_documents d JOIN billing_items i ON i.document_id = d.id
          WHERE i.service_id = $1 AND d.customer_id = $2 AND d.doc_type = 'INV' AND d.status IN ('APPROVED','SENT','PAID')
          ORDER BY d.created_at DESC LIMIT 5",
    )
    .bind(s.id)
    .bind(c.id)
    .fetch_all(&state.db)
    .await?;
    let subtitle = format!("{} · {}", s.service_code, match s.service_line.as_str() { "NETWORK" => "Wise Network", "MANAGED" => "Wise Managed", _ => "Wise Cloud" });
    let title = s.service_name.clone();
    page(&state, &headers, Some(&user), "client/service.html", context! { title, subtitle, s, docs, invoices }).await
}
