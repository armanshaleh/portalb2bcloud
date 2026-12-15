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

#[derive(Debug, Clone, Serialize)]
pub struct CurrentUser {
    pub id: Uuid,
    pub email: String,
    pub full_name: String,
    pub roles: Vec<String>,
    pub is_staff: bool,
    pub is_superuser: bool,
    pub is_manager: bool,
    pub totp_enabled: bool,
    pub language: String,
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
    sqlx::query("UPDATE users SET last_sign_in_at = now() WHERE id = $1").bind(user_id).execute(db).await?;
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
}

async fn resolve(state: &AppState, headers: &HeaderMap) -> AppResult<Option<CurrentUser>> {
    let Some(token) = cookie(headers, SESSION_COOKIE).filter(|t| t.len() == 64) else { return Ok(None) };
    let hash = sha256_hex(&token);
    let row: Option<SessionRow> = sqlx::query_as(
        "SELECT s.user_id, s.remember, s.last_seen_at, u.email, u.full_name, account_enabled(u.id) AS enabled,
                u.totp_enabled_at IS NOT NULL AS totp_enabled, u.language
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
    let is_superuser = roles.iter().any(|r| r == "superuser");
    let is_manager = is_superuser || roles.iter().any(|r| r == "admin");
    let is_staff = is_manager || roles.iter().any(|r| r == "operator");
    Ok(Some(CurrentUser {
        id: row.user_id,
        email: row.email,
        full_name: row.full_name,
        roles,
        is_staff,
        is_superuser,
        is_manager,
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
        MaybeUser::from_request_parts(parts, state).await?.0.ok_or(AppError::Unauthenticated)
    }
}

/// Superuser, admin or operator.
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
        Ok(Staff(u))
    }
}

/// Superuser or admin (user management).
pub struct Manager(pub CurrentUser);

impl FromRequestParts<AppState> for Manager {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let u = Staff::from_request_parts(parts, state).await?.0;
        if !u.is_manager {
            return Err(AppError::flash("/backend/dashboard", "User management needs an admin or superuser role."));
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
            return Err(AppError::flash("/backend/dashboard", "Company settings need a superuser role."));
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
