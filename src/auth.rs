//! Sessions and role extractors. Replaces Supabase Auth + RLS role checks.
//!
//! Remember me: checked = 30-day sliding session; unchecked = signed out after 4h idle
//! (enforced server-side; the original relied on browser localStorage).

use crate::error::{AppError, AppResult};
use crate::security::{random_hex, sha256_hex};
use crate::state::AppState;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{header, HeaderMap};
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

pub const SESSION_COOKIE: &str = "wc_session";
const REMEMBER_DAYS: i64 = 30;
const IDLE_HOURS: i64 = 4;

#[cfg(test)]
mod tests {
    #[test]
    fn level_capabilities() {
        use axum::http::Method;
        let caps = |l: &str, d: &[&str]| super::Caps::from_level(Some(l), &d.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let tek = caps("STAFF", &["NOC"]);
        assert!(tek.spk && tek.noc && !tek.noc_manage && !tek.dashboard && !tek.sales && !tek.finance);
        assert!(!super::area_allowed(&tek, &Method::GET, "/backend/billing"));
        assert!(super::area_allowed(&tek, &Method::GET, "/backend/wo"));
        let fin = caps("STAFF", &["FINANCE", "LEGAL"]);
        assert!(fin.finance && fin.customers && fin.legal && !fin.sales && !fin.noc && !fin.manage_staff && !fin.approve);
        assert!(!super::area_allowed(&fin, &Method::GET, "/backend/sales"));
        let mgr = caps("MANAGER", &["SALES", "NOC"]);
        assert!(mgr.sales && mgr.noc && mgr.noc_manage && mgr.spk && !mgr.finance && !mgr.approve);
        let cl = caps("CLEVEL", &[]);
        assert!(cl.approve && cl.manage_staff && cl.finance && cl.procurement && !cl.settings);
        let d = caps("ADMINISTRATOR", &[]);
        assert!(d.settings && d.manage_staff && d.procurement && d.approve);
        let inv = caps("INVESTOR", &[]);
        assert!(inv.investor && inv.dashboard && !inv.customers && !inv.finance);
        assert!(super::area_allowed(&inv, &Method::GET, "/backend/reports"));
        assert!(super::area_allowed(&inv, &Method::GET, "/backend/reports/costs"));
        assert!(!super::area_allowed(&inv, &Method::GET, "/backend/billing"));
        assert!(!super::area_allowed(&inv, &Method::POST, "/backend/reports"));
    }

    use super::*;
    #[test]
    fn client_ip_resolution() {
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", "6.6.6.6, 203.0.113.9".parse().unwrap());
        let peer = Some("127.0.0.1".parse().unwrap());
        assert_eq!(resolve_client_ip(&h, peer, true), "203.0.113.9");
        assert_eq!(resolve_client_ip(&h, peer, false), "127.0.0.1");
        h.insert("x-forwarded-for", "not-an-ip".parse().unwrap());
        assert_eq!(resolve_client_ip(&h, peer, true), "127.0.0.1");
    }
}

/// Staff levels, highest first: (code, label).
pub const LEVELS: [(&str, &str); 5] = [
    ("ADMINISTRATOR", "Administrator (Director)"),
    ("CLEVEL", "Level 3 (C Level)"),
    ("MANAGER", "Level 2 (Manager)"),
    ("STAFF", "Level 1 (Staff)"),
    ("INVESTOR", "Level 0 (Investor)"),
];

/// Divisions decide the menus of Managers and Staff: (code, label).
pub const DIVISIONS: [(&str, &str); 5] = [("SALES", "Sales"), ("FINANCE", "Finance/Admin"), ("NOC", "NOC/Engineering"), ("PROCUREMENT", "Procurement"), ("LEGAL", "Legal")];

/// Roles kept in user_roles for a level + divisions (notifications are addressed by these).
pub fn derived_roles(level: &str, divisions: &[String]) -> Vec<&'static str> {
    let has = |d: &str| divisions.iter().any(|x| x == d);
    let mut out = Vec::new();
    match level {
        "ADMINISTRATOR" => out.push("direktur"),
        "CLEVEL" => out.push("cto"),
        "INVESTOR" => out.push("investor"),
        "MANAGER" => out.push("manager"),
        _ => out.push("staff"),
    }
    if matches!(level, "MANAGER" | "STAFF") && (has("FINANCE") || has("LEGAL")) {
        out.push("admin");
    }
    if level == "STAFF" && has("NOC") {
        out.push("teknisi");
    }
    out
}

/// What a staff member may use, derived from their roles:
/// Direktur everything · CTO sales, finance, procurement, NOC · Manager sales, NOC, SPK ·
/// Admin admin (customers), legal, finance · Teknisi SPK only.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Caps {
    pub dashboard: bool,
    pub sales: bool,
    pub customers: bool,
    pub legal: bool,
    pub finance: bool,
    pub noc: bool,
    pub spk: bool,
    pub procurement: bool,
    pub audit: bool,
    pub settings: bool,
    pub manage_staff: bool,
    /// Approves documents up to the C Level limit (pre-orders, quotations/invoices < Rp10 jt).
    pub approve: bool,
    /// Issues work orders, sees every work order and approves the BAA (NOC managers and above).
    pub noc_manage: bool,
    /// Level 0: dashboard and reports only, read-only.
    pub investor: bool,
}

impl Caps {
    /// Administrator: everything · C Level: everything but Settings · Manager/Staff: the menus of their divisions
    /// (Managers of NOC also issue work orders and approve the BAA) · Investor: dashboard and reports, read-only.
    pub fn from_level(level: Option<&str>, divisions: &[String]) -> Caps {
        let Some(level) = level else { return Caps::default() };
        let has = |d: &str| divisions.iter().any(|x| x == d);
        let top = matches!(level, "ADMINISTRATOR" | "CLEVEL");
        let admin = level == "ADMINISTRATOR";
        let mgr = level == "MANAGER";
        let staffish = matches!(level, "MANAGER" | "STAFF");
        let div = |d: &str| top || (staffish && has(d));
        if level == "INVESTOR" {
            return Caps { dashboard: true, investor: true, ..Caps::default() };
        }
        Caps {
            dashboard: top || (staffish && (has("SALES") || has("FINANCE") || has("PROCUREMENT") || has("LEGAL") || mgr)),
            sales: div("SALES"),
            customers: div("FINANCE"),
            legal: div("LEGAL"),
            finance: div("FINANCE"),
            noc: div("NOC"),
            spk: div("NOC"),
            procurement: div("PROCUREMENT"),
            audit: top,
            settings: admin,
            manage_staff: top,
            approve: top,
            noc_manage: top || (mgr && has("NOC")),
            investor: false,
        }
    }
}

/// The lowest level that opens a backend area (shown on the 403 page).
pub fn min_level(path: &str) -> &'static str {
    let under = |x: &str| path == x || path.starts_with(&format!("{x}/"));
    if under("/backend/settings") {
        "Administrator"
    } else if under("/backend/audit-logs") || under("/backend/quote-terms") || path.starts_with("/app/users") {
        "C Level"
    } else {
        "Staff of the related division"
    }
}

/// Whether a backend path is open for these capabilities (the Staff extractor checks every backend request).
pub fn area_allowed(c: &Caps, method: &axum::http::Method, path: &str) -> bool {
    let under = |x: &str| path == x || path.starts_with(&format!("{x}/"));
    let post = method == axum::http::Method::POST;
    if c.investor {
        return !post && (under("/backend/dashboard") || under("/backend/reports") || path == "/backend/procurement/report");
    }
    if under("/backend/settings") {
        c.settings
    } else if under("/backend/quote-terms") {
        c.approve || c.settings
    } else if under("/backend/audit-logs") {
        c.audit
    } else if under("/backend/sales") || under("/backend/orders") || under("/backend/products") || under("/backend/prices") || under("/backend/categories") {
        c.sales
    } else if under("/backend/users") || under("/backend/invitations") {
        c.customers || c.manage_staff
    } else if under("/backend/customers") {
        if post && path.ends_with("/merge-invoices") {
            c.customers || c.finance
        } else if post {
            c.customers
        } else {
            c.customers || c.sales || c.noc || c.finance
        }
    } else if under("/backend/contracts") {
        c.legal
    } else if under("/backend/billing") {
        // Sales see quotations only; the handlers keep invoices to finance.
        c.finance || c.sales
    } else if under("/backend/reports/costs") {
        c.procurement
    } else if path == "/backend/reports" {
        // Revenue tab; procurement-only staff are sent on to the Costs tab by the handler.
        c.finance || c.procurement
    } else if under("/backend/reports") {
        c.finance
    } else if under("/backend/services") || under("/backend/tickets") || under("/backend/monitors") || under("/backend/announcements") {
        c.noc
    } else if under("/backend/docs") {
        c.sales || c.legal || c.approve || c.noc
    } else if under("/backend/wo") {
        c.spk
    } else if under("/backend/procurement") {
        c.procurement
    } else if under("/backend/dashboard") {
        c.dashboard
    } else {
        true
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CurrentUser {
    pub id: Uuid,
    pub email: String,
    pub full_name: String,
    pub roles: Vec<String>,
    /// Staff level (None for customers).
    pub level: Option<String>,
    pub divisions: Vec<String>,
    pub is_staff: bool,
    /// Direktur.
    pub is_superuser: bool,
    pub caps: Caps,
    pub totp_enabled: bool,
    pub language: String,
}

impl CurrentUser {
    /// Finance sees every billing document; sales only quotations.
    pub fn can_doc(&self, doc_type: &str) -> bool {
        self.caps.finance || (self.caps.sales && doc_type == "QUO")
    }
}

pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .map(str::trim)
        .find_map(|c| c.strip_prefix(name).and_then(|r| r.strip_prefix('=')).map(str::to_string))
}

pub fn session_cookie(token: &str, remember: bool, secure: bool) -> String {
    let mut c = format!("{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax");
    if remember {
        c.push_str(&format!("; Max-Age={}", REMEMBER_DAYS * 86_400));
    }
    if secure {
        c.push_str("; Secure");
    }
    c
}

pub fn clear_session_cookie(secure: bool) -> String {
    format!("{SESSION_COOKIE}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax{}", if secure { "; Secure" } else { "" })
}

pub const CLIENT_IP_HEADER: &str = "x-wc-client-ip";

/// Client address resolved by the `client_ip` middleware (never taken from the raw request).
pub fn client_ip(headers: &HeaderMap) -> String {
    headers.get(CLIENT_IP_HEADER).and_then(|v| v.to_str().ok()).unwrap_or("unknown").to_string()
}

/// Peer address, or the proxy-provided one when TRUST_PROXY is on (rightmost X-Forwarded-For hop,
/// i.e. the one our own proxy appended, then X-Real-IP).
pub fn resolve_client_ip(headers: &HeaderMap, peer: Option<std::net::IpAddr>, trust_proxy: bool) -> String {
    let from_proxy = || {
        headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').map(str::trim).find(|s| !s.is_empty()).map(str::to_string))
            .or_else(|| headers.get("x-real-ip").and_then(|v| v.to_str().ok()).map(|s| s.trim().to_string()))
            .filter(|s| s.parse::<std::net::IpAddr>().is_ok())
    };
    let ip = if trust_proxy { from_proxy().or_else(|| peer.map(|p| p.to_string())) } else { peer.map(|p| p.to_string()) };
    ip.unwrap_or_else(|| "unknown".into()).chars().take(64).collect()
}

pub async fn create_session(db: &PgPool, user_id: Uuid, remember: bool, headers: &HeaderMap) -> AppResult<String> {
    let token = random_hex(32);
    let ttl = if remember { Duration::days(REMEMBER_DAYS) } else { Duration::hours(IDLE_HOURS) };
    let ua: Option<String> = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).map(|s| s.chars().take(300).collect());
    sqlx::query("INSERT INTO sessions (token_hash, user_id, remember, expires_at, ip, user_agent) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(sha256_hex(&token))
        .bind(user_id)
        .bind(remember)
        .bind(Utc::now() + ttl)
        .bind(client_ip(headers))
        .bind(ua)
        .execute(db)
        .await?;
    sqlx::query("UPDATE users SET last_sign_in_at = now(), login_count = login_count + 1 WHERE id = $1").bind(user_id).execute(db).await?;
    Ok(token)
}

pub async fn destroy_session(db: &PgPool, headers: &HeaderMap) {
    if let Some(t) = cookie(headers, SESSION_COOKIE) {
        let _ = sqlx::query("DELETE FROM sessions WHERE token_hash = $1").bind(sha256_hex(&t)).execute(db).await;
    }
}

/// Signs a user out everywhere (password change, disable, archive).
pub async fn revoke_all_sessions(db: &PgPool, user_id: Uuid) -> AppResult<()> {
    sqlx::query("DELETE FROM sessions WHERE user_id = $1").bind(user_id).execute(db).await?;
    Ok(())
}

pub async fn load_roles(db: &PgPool, user_id: Uuid) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar("SELECT role::text FROM user_roles WHERE user_id = $1 ORDER BY role").bind(user_id).fetch_all(db).await?)
}

#[derive(sqlx::FromRow)]
struct SessionRow {
    user_id: Uuid,
    remember: bool,
    last_seen_at: DateTime<Utc>,
    email: String,
    full_name: String,
    enabled: bool,
    totp_enabled: bool,
    language: String,
    staff_level: Option<String>,
    divisions: Vec<String>,
}

async fn resolve(state: &AppState, headers: &HeaderMap) -> AppResult<Option<CurrentUser>> {
    let Some(token) = cookie(headers, SESSION_COOKIE).filter(|t| t.len() == 64) else { return Ok(None) };
    let hash = sha256_hex(&token);
    let row: Option<SessionRow> = sqlx::query_as(
        "SELECT s.user_id, s.remember, s.last_seen_at, u.email, u.full_name, account_enabled(u.id) AS enabled,
                u.totp_enabled_at IS NOT NULL AS totp_enabled, u.language, u.staff_level, u.divisions
         FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = $1 AND s.expires_at > now()",
    )
    .bind(&hash)
    .fetch_optional(&state.db)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let now = Utc::now();
    if !row.enabled || (!row.remember && now - row.last_seen_at > Duration::hours(IDLE_HOURS)) {
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1").bind(&hash).execute(&state.db).await?;
        return Ok(None);
    }
    if now - row.last_seen_at > Duration::seconds(60) {
        let ttl = if row.remember { Duration::days(REMEMBER_DAYS) } else { Duration::hours(IDLE_HOURS) };
        sqlx::query("UPDATE sessions SET last_seen_at = now(), expires_at = $2 WHERE token_hash = $1")
            .bind(&hash)
            .bind(now + ttl)
            .execute(&state.db)
            .await?;
    }
    let roles = load_roles(&state.db, row.user_id).await?;
    let is_superuser = row.staff_level.as_deref() == Some("ADMINISTRATOR");
    let is_staff = row.staff_level.is_some();
    let caps = Caps::from_level(row.staff_level.as_deref(), &row.divisions);
    Ok(Some(CurrentUser {
        id: row.user_id,
        email: row.email,
        full_name: row.full_name,
        roles,
        level: row.staff_level,
        divisions: row.divisions,
        is_staff,
        is_superuser,
        caps,
        totp_enabled: row.totp_enabled,
        language: row.language,
    }))
}

/// Optional user (public pages).
pub struct MaybeUser(pub Option<CurrentUser>);

impl FromRequestParts<AppState> for MaybeUser {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        if let Some(u) = parts.extensions.get::<CurrentUser>() {
            return Ok(MaybeUser(Some(u.clone())));
        }
        let u = resolve(state, &parts.headers).await?;
        if let Some(u) = &u {
            parts.extensions.insert(u.clone());
        }
        Ok(MaybeUser(u))
    }
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        match MaybeUser::from_request_parts(parts, state).await?.0 {
            Some(u) => {
                // Sales tidak boleh membuka data pegangan orang lain, lewat halaman maupun berkas.
                if crate::routes::am::own_only(&u) && crate::routes::am::hidden(&state.db, u.id, parts.uri.path()).await? {
                    return Err(AppError::NotFound);
                }
                Ok(u)
            }
            // A session cookie that no longer matches a live session: show "session ended" rather than the bare sign-in page.
            None if cookie(&parts.headers, SESSION_COOKIE).is_some_and(|t| t.len() == 64) && parts.method == axum::http::Method::GET => Err(AppError::SessionExpired),
            None => Err(AppError::Unauthenticated),
        }
    }
}

/// Any staff role; the requested backend area must be open for the user's roles.
pub struct Staff(pub CurrentUser);

impl FromRequestParts<AppState> for Staff {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let u = CurrentUser::from_request_parts(parts, state).await?;
        if !u.is_staff {
            return Err(AppError::flash("/user/dashboard", "That page is for Wise Zone staff only."));
        }
        if state.cfg.require_staff_2fa && !u.totp_enabled {
            return Err(AppError::flash("/account", "Enable two-factor authentication to use the backend."));
        }
        if !area_allowed(&u.caps, &parts.method, parts.uri.path()) {
            // Teknisi-only accounts start on their SPK list.
            let home = if u.caps.dashboard { "/backend/dashboard" } else if u.caps.spk { "/backend/wo" } else { "/account" };
            if parts.uri.path() == "/backend/dashboard" {
                return Err(AppError::Redirect(home.to_string()));
            }
            if parts.method == axum::http::Method::GET {
                return Err(AppError::ForbiddenLevel(min_level(parts.uri.path())));
            }
            return Err(AppError::flash(home, "Your role has no access to that page."));
        }
        Ok(Staff(u))
    }
}

/// Staff who manage staff accounts (Direktur, CTO).
pub struct Manager(pub CurrentUser);

impl FromRequestParts<AppState> for Manager {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let u = Staff::from_request_parts(parts, state).await?.0;
        if !u.caps.manage_staff {
            return Err(AppError::flash("/backend/dashboard", "Staff accounts are managed by the Administrator or C Level."));
        }
        Ok(Manager(u))
    }
}

/// Superuser (Direktur): company settings.
pub struct Superuser(pub CurrentUser);

impl FromRequestParts<AppState> for Superuser {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let u = Staff::from_request_parts(parts, state).await?.0;
        if !u.is_superuser {
            return Err(AppError::flash("/backend/dashboard", "Company settings are for the Administrator."));
        }
        Ok(Superuser(u))
    }
}

/// Signed-in customer account (not staff).
pub struct Client(pub CurrentUser);

impl FromRequestParts<AppState> for Client {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let u = CurrentUser::from_request_parts(parts, state).await?;
        if u.is_staff {
            return Err(AppError::flash("/backend/dashboard", "Staff accounts use the backend pages."));
        }
        Ok(Client(u))
    }
}
