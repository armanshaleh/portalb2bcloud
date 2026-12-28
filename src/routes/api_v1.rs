//! JSON API for the SvelteKit frontend (served under /app). Reads have their own endpoints here; actions reuse the
//! existing form routes: a request with `x-wz-app: 1` gets `{ok, message, redirect}` instead of a redirect + toast.

use super::staff::{users_data, UsersData};
use crate::auth::{self, CurrentUser, Staff};
use crate::error::AppResult;
use crate::render::{asset_version, BRAND_NAME};
use crate::state::AppState;
use axum::body::Body;
use axum::extract::{Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const APP_HEADER: &str = "x-wz-app";

pub fn wants_json(headers: &HeaderMap) -> bool {
    headers.get(APP_HEADER).and_then(|v| v.to_str().ok()) == Some("1")
}

/// Pages the app may read as JSON (their template context) instead of HTML. Each group is added after its
/// context has been checked for anything the HTML page would not show.
/// Halaman portal (staf & pelanggan) yang tampilannya hanya ada di aplikasi Svelte (/app); template HTML lamanya sudah dihapus.
pub fn app_template(template: &str) -> bool {
    const APP: &[&str] = &["billing_doc.html", "doc_view.html", "notifications.html", "account.html", "ticket_view.html", "recovery_codes.html", "contract_view.html"];
    template.starts_with("client/") || template.starts_with("staff/") || APP.contains(&template)
}

pub fn json_page(headers: &HeaderMap, template: &str) -> bool {
    // Halaman yang sudah dibangun ulang di aplikasi Svelte (/app) membaca data halaman ini sebagai JSON.
    // Daftar eksplisit: konteks halaman lain bisa memuat data yang tidak ditampilkan.
    wants_json(headers) && app_template(template)
}

/// Alamat lama halaman yang sudah dibangun ulang di Svelte → halaman baru di /app (GET dari browser saja; JSON tetap dilayani).
pub async fn app_redirect(req: Request, next: Next) -> Response {
    // Alamat lama Surat Perintah Kerja (/spk) masih ada di notifikasi dan email yang sudah terkirim.
    if req.method() == axum::http::Method::GET {
        let uri = req.uri().path_and_query().map(|p| p.as_str()).unwrap_or_default();
        if uri.starts_with("/backend/spk") || uri.starts_with("/app/backend/spk") {
            return axum::response::Redirect::to(&uri.replacen("/backend/spk", "/backend/wo", 1)).into_response();
        }
    }
    if req.method() == axum::http::Method::GET && !wants_json(req.headers()) {
        let path = req.uri().path();
        let uuid = |p: &str| p.len() == 36 && p.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        let seg: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let moved = match seg.as_slice() {
            ["user", "dashboard" | "services" | "billing" | "contracts" | "tickets" | "network" | "announcements" | "orders" | "verification"] => true,
            ["user", "tickets", "new"] | ["notifications"] | ["account"] => true,
            ["backend", "dashboard" | "sales" | "orders" | "products" | "tickets" | "monitors" | "announcements" | "wo" | "docs" | "billing" | "procurement" | "services" | "audit-logs" | "reports" | "contracts" | "settings" | "quote-terms"] => true,
            ["backend", "procurement", "vendors"] | ["backend", "reports", "costs"] => true,
            ["backend", "procurement", "vendors", id] => uuid(id),
            ["backend", "procurement", "new"] | ["backend", "billing", "new"] => true,
            ["backend", "billing", id, "edit"] => uuid(id),
            ["backend", "billing", id] => uuid(id),
            ["backend", "services", id] | ["backend", "wo", id] | ["backend", "customers", id] | ["backend", "docs", id] | ["backend", "contracts", id] => uuid(id),
            ["backend", "procurement", id] => uuid(id),
            ["backend", "monitors", id] => uuid(id),
            ["backend", "tickets", id] => uuid(id),
            ["backend", "products", "new"] => true,
            ["backend", "products", id] => uuid(id),
            ["backend", "sales", "prospects", id] => uuid(id),
            ["user", "services" | "billing" | "docs" | "tickets" | "contracts", id] => uuid(id),
            _ => false,
        };
        if moved {
            let q = req.uri().query().map(|q| format!("?{q}")).unwrap_or_default();
            return axum::response::Redirect::to(&format!("/app{path}{q}")).into_response();
        }
    }
    next.run(req).await
}

/// Turns the redirect + toast of a form action into JSON for the app: `{ok, message, redirect}`.
/// A redirect without a toast (for example to the sign-in page) comes back as `{ok: false, redirect}`.
pub async fn json_actions(req: Request, next: Next) -> Response {
    if !wants_json(req.headers()) {
        return next.run(req).await;
    }
    let res = next.run(req).await;
    if !res.status().is_redirection() {
        return res;
    }
    let to = res.headers().get(header::LOCATION).and_then(|v| v.to_str().ok()).unwrap_or("/").to_string();
    let flash = res
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|c| c.strip_prefix(&format!("{}=", crate::flash::COOKIE)).map(|v| v.split(';').next().unwrap_or("").to_string()))
        .filter(|v| !v.is_empty());
    let mut fake = HeaderMap::new();
    let body = match flash {
        Some(raw) => {
            if let Ok(v) = HeaderValue::from_str(&format!("{}={raw}", crate::flash::COOKIE)) {
                fake.insert(header::COOKIE, v);
            }
            let f = crate::flash::read(&fake);
            let ok = f.as_ref().map(|f| f.kind == "success").unwrap_or(false);
            // "Urungkan": target and fields of the undo action, when the route offers one.
            let undo = f.as_ref().and_then(|f| f.undo_action.clone().map(|action| {
                let fields: serde_json::Map<String, serde_json::Value> = f.undo_fields.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
                json!({ "action": action, "fields": fields })
            }));
            let msg = f.map(|f| crate::i18n::tr(&f.msg)).unwrap_or_default();
            json!({ "ok": ok, "message": msg, "redirect": to, "undo": undo })
        }
        None => json!({ "ok": false, "redirect": to, "auth": to.starts_with("/auth") }),
    };
    let mut out = (StatusCode::OK, Json(body)).into_response();
    // Other cookies (session renewals) still reach the browser; the toast cookie does not.
    for c in res.headers().get_all(header::SET_COOKIE) {
        if !c.to_str().unwrap_or("").starts_with(crate::flash::COOKIE) {
            out.headers_mut().append(header::SET_COOKIE, c.clone());
        }
    }
    out
}

#[derive(Serialize)]
struct NavItem {
    href: &'static str,
    label: String,
    icon: &'static str,
    section: String,
}

fn nav_for(user: &CurrentUser) -> Vec<NavItem> {
    // Menu order and groups follow the Wise Zone design canvas (CLAUDE.md, "Menu staf").
    if !user.is_staff {
        let client: [(&str, &str, &str, &str); 8] = [
            ("/app/user/dashboard", "Overview", "layout-dashboard", ""),
            ("/app/user/services", "My Services", "server-2", "Services"),
            ("/app/user/orders", "Order Service", "shopping-cart", "Services"),
            ("/app/user/contracts", "Legal Contracts", "signature", "Services"),
            ("/app/user/billing", "Billing & Invoices", "receipt-2", "Finance"),
            ("/app/user/tickets", "Support & DC Tickets", "lifebuoy", "Support"),
            ("/app/user/network", "Network Status", "activity", "Support"),
            ("/app/user/announcements", "Announcements", "speakerphone", "Support"),
        ];
        return client
            .into_iter()
            .map(|(href, label, icon, section)| NavItem { href, label: crate::i18n::tr(label), icon, section: if section.is_empty() { String::new() } else { crate::i18n::tr(section) } })
            .collect();
    }
    let c = &user.caps;
    let staff: [(&str, &str, &str, &str, bool); 18] = [
        ("/app/backend/dashboard", "Overview", "layout-dashboard", "", c.dashboard),
        ("/app/backend/sales", "Prospects & Quotations", "target", "Selling", c.sales),
        ("/app/backend/orders", "Orders", "shopping-cart", "Selling", c.sales),
        ("/app/backend/products", "Products & Pricing", "package", "Selling", c.sales),
        ("/app/users?tab=customers", "Customers", "users", "Customers", c.customers),
        ("/app/backend/wo", "Work Orders (SPK)", "clipboard-check", "Services", c.spk),
        ("/app/backend/services", "Active Services", "server-2", "Services", c.noc),
        ("/app/backend/docs", "Service Documents", "file-text", "Services", c.sales || c.legal || c.approve || c.noc),
        ("/app/backend/billing", "Billing", "receipt-2", "Finance", c.finance || c.sales),
        ("/app/backend/procurement", "Vendor Procurement", "truck-delivery", "Finance", c.procurement),
        ("/app/backend/reports", "Reports", "chart-bar", "Finance", c.finance || c.investor || c.procurement),
        ("/app/backend/tickets", "Support Tickets", "lifebuoy", "Operations", c.noc),
        ("/app/backend/monitors", "Network Monitor", "activity", "Operations", c.noc),
        ("/app/backend/announcements", "Announcements", "speakerphone", "Operations", c.noc),
        ("/app/users?tab=staff", "Staff Accounts", "user", "System", c.manage_staff),
        ("/app/backend/audit-logs", "Audit Logs", "history", "System", c.audit),
        ("/app/backend/quote-terms", "Quotation Terms", "file-text", "System", c.approve && !c.settings),
        ("/app/backend/settings", "Settings", "settings", "System", c.settings),
    ];
    staff
        .into_iter()
        .filter(|i| i.4)
        .map(|(href, label, icon, section, _)| NavItem { href, label: crate::i18n::tr(label), icon, section: if section.is_empty() { String::new() } else { crate::i18n::tr(section) } })
        .collect()
}

/// Who is signed in, what they may open, and the bits the app shell needs.
pub async fn me(State(state): State<AppState>, headers: HeaderMap, user: CurrentUser) -> AppResult<Json<Value>> {
    let lang = crate::i18n::resolve(&headers, Some(user.language.as_str()));
    crate::i18n::set_current(lang);
    let unread: i64 = sqlx::query_scalar("SELECT count(*) FROM notifications WHERE user_id = $1 AND read_at IS NULL").bind(user.id).fetch_one(&state.db).await?;
    // Sapaan Ringkasan: pelanggan disapa dengan nama direktur/perorangan, bukan nama perusahaan.
    let (login, joined): (i32, bool) = sqlx::query_as("SELECT login_count, self_registered FROM users WHERE id = $1").bind(user.id).fetch_one(&state.db).await?;
    let person: Option<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT CASE WHEN customer_type::text = 'ENT' THEN director_name ELSE full_name END,
                CASE WHEN customer_type::text = 'ENT' THEN COALESCE(NULLIF(director_position, ''), 'Director') END,
                CASE WHEN status::text = 'SUSPENDED' THEN NULL
                     WHEN status::text = 'VERIFIED' AND (customer_verification_level(id) = 'ADVANCED'
                          OR (customer_type::text = 'IND' AND customer_verification_level(id) = 'BASIC')) THEN 'ADVANCED'
                     WHEN EXISTS (SELECT 1 FROM legal_documents d WHERE d.customer_id = customers.id AND d.status = 'PENDING') THEN 'REVIEW'
                END
           FROM customers WHERE user_id = $1")
        .bind(user.id)
        .fetch_optional(&state.db)
        .await?;
    let (name, position, verification) = person.unwrap_or((None, None, None));
    let kind = if login > 1 { "back" } else if joined { "join" } else { "first" };
    Ok(Json(json!({
        "greeting": { "kind": kind, "login": login, "name": name, "position": position, "verification": verification },
        "user": { "id": user.id, "email": user.email, "name": user.full_name, "level": user.level, "divisions": user.divisions, "is_superuser": user.is_superuser, "is_staff": user.is_staff },
        "home": if !user.is_staff { "/app/user/dashboard" } else if user.caps.dashboard { "/app/backend/dashboard" } else { "/app/backend/wo" },
        "caps": user.caps,
        "lang": lang,
        "unread": unread,
        "nav": nav_for(&user),
        "brand": BRAND_NAME,
        "asset_v": asset_version(),
    })))
}

/// The translation table for the signed-in user's language (empty for English, the source language).
pub async fn i18n(headers: HeaderMap, user: CurrentUser) -> Response {
    let lang = crate::i18n::resolve(&headers, Some(user.language.as_str()));
    let body = if lang == "id" { include_str!("../../i18n/id.json") } else { "{}" };
    ([(header::CONTENT_TYPE, "application/json; charset=utf-8"), (header::CACHE_CONTROL, "private, no-cache")], body).into_response()
}

#[derive(Deserialize)]
pub struct UsersQuery {
    view: Option<String>,
}

pub async fn users(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<UsersQuery>) -> AppResult<Json<Value>> {
    let lang = crate::i18n::resolve(&headers, Some(user.language.as_str()));
    crate::i18n::set_current(lang);
    if !(user.caps.customers || user.caps.manage_staff) {
        return Err(crate::error::AppError::NotFound);
    }
    let view = q.view.filter(|v| matches!(v.as_str(), "active" | "invites" | "archived"));
    let UsersData { staff, customers, invitations, view } = users_data(&state, view).await?;
    // Angka di tab saringan dihitung dari pelanggan aktif, juga saat melihat Undangan atau Diarsipkan.
    let active_customers = if view != "active" && user.caps.customers { Some(users_data(&state, None).await?.customers) } else { None };
    let archived_count: i64 = sqlx::query_scalar("SELECT count(*) FROM customers WHERE archived_at IS NOT NULL").fetch_one(&state.db).await?;
    let grantable: Vec<&str> = auth::LEVELS.iter().map(|l| l.0).filter(|l| user.is_superuser || matches!(*l, "MANAGER" | "STAFF")).collect();
    let can_assign = !user.caps.sales || user.caps.approve;
    let managers = if can_assign { super::am::sales_staff(&state.db).await? } else { Vec::new() };
    Ok(Json(json!({
        "can_assign": can_assign,
        "managers": managers,
        "can": { "staff": user.caps.manage_staff, "customers": user.caps.customers, "superuser": user.is_superuser },
        "me": user.id,
        "view": view,
        "archived_count": archived_count,
        "active_customers": match active_customers { Some(c) => serde_json::to_value(c).map_err(anyhow::Error::from)?, None => Value::Null },
        "staff": if user.caps.manage_staff { serde_json::to_value(staff).map_err(anyhow::Error::from)? } else { json!([]) },
        "customers": if user.caps.customers { serde_json::to_value(customers).map_err(anyhow::Error::from)? } else { json!([]) },
        "invitations": if user.caps.customers { serde_json::to_value(invitations).map_err(anyhow::Error::from)? } else { json!([]) },
        "levels": auth::LEVELS.iter().map(|(c, l)| json!({ "code": c, "label": crate::i18n::tr(l) })).collect::<Vec<_>>(),
        "grantable": grantable,
        "divisions": auth::DIVISIONS.iter().map(|(c, l)| json!({ "code": c, "label": crate::i18n::tr(l) })).collect::<Vec<_>>(),
        "suggested_password": crate::security::generate_password(),
    })))
}

/// Serves the built SvelteKit app (web/build) under /app; unknown paths get index.html so client routing works.
pub async fn app_files(req: Request) -> Response {
    let dir = std::env::var("WEB_DIR").unwrap_or_else(|_| "web/build".into());
    let path = req.uri().path().trim_start_matches("/app").trim_start_matches('/');
    let safe = !path.split('/').any(|seg| seg == ".." || seg.starts_with('.'));
    let file = std::path::Path::new(&dir).join(if path.is_empty() || !safe { "index.html" } else { path });
    let (bytes, name) = match tokio::fs::read(&file).await {
        Ok(b) if file.is_file() => (b, file.to_string_lossy().to_string()),
        _ => match tokio::fs::read(std::path::Path::new(&dir).join("index.html")).await {
            Ok(b) => (b, "index.html".to_string()),
            Err(_) => return (StatusCode::NOT_FOUND, "The new app is not built yet (web/build).").into_response(),
        },
    };
    let mime = match name.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "woff2" => "font/woff2",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    };
    // Hashed build assets never change; the HTML entry must always be fresh.
    let cache = if name.contains("/_app/immutable/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    let mut res = ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache)], Body::from(bytes.clone())).into_response();
    if name.ends_with(".html") {
        // Same policy as every page, plus the hash of each inline bootstrap script SvelteKit writes into the entry page.
        let html = String::from_utf8_lossy(&bytes);
        let hashes: Vec<String> = inline_scripts(&html).iter().map(|s| format!("'sha256-{}'", b64(&sha256(s.as_bytes())))).collect();
        let csp = super::CSP.replace("script-src 'self'", &format!("script-src 'self' {}", hashes.join(" ")));
        if let Ok(v) = HeaderValue::from_str(&csp) {
            res.headers_mut().insert(header::CONTENT_SECURITY_POLICY, v);
        }
    }
    res
}

fn inline_scripts(html: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find("<script") {
        let Some(gt) = rest[i..].find('>') else { break };
        let open = &rest[i..i + gt];
        let body_start = i + gt + 1;
        let Some(end) = rest[body_start..].find("</script>") else { break };
        if !open.contains(" src=") {
            out.push(&rest[body_start..body_start + end]);
        }
        rest = &rest[body_start + end + 9..];
    }
    out
}

fn sha256(data: &[u8]) -> Vec<u8> {
    use sha2::Digest;
    sha2::Sha256::digest(data).to_vec()
}

fn b64(data: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(data)
}
