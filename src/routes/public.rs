//! Public pages: sign-in, captcha, password reset, invitation-only KYC registration.

use crate::auth::{self, MaybeUser};
use crate::error::{AppError, AppResult};
use crate::flash::{redirect, redirect_ok};
use crate::render::{page, STATIC};
use crate::security::{self, sha256_hex, valid_email, CAPTCHA_COOKIE};
use crate::state::AppState;
use crate::storage::clean_name;
use crate::util::{audit, read_multipart, FormData};
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Form;
use minijinja::context;
use serde::Deserialize;
use uuid::Uuid;

fn home_for(u: &auth::CurrentUser) -> &'static str {
    if u.is_staff { "/backend/dashboard" } else { "/user/dashboard" }
}

pub async fn index(MaybeUser(u): MaybeUser) -> Response {
    match u {
        Some(u) => redirect(home_for(&u)),
        None => redirect("/auth"),
    }
}

pub async fn healthz(State(state): State<AppState>) -> Response {
    match sqlx::query("SELECT 1").execute(&state.db).await {
        Ok(_) => (StatusCode::OK, "ok").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "db unavailable").into_response(),
    }
}

pub async fn static_file(Path(path): Path<String>) -> Response {
    // Pengembangan: DEV_ASSETS_DIR=<repo> menyajikan static/ dari disk.
    let disk: Option<Vec<u8>> = std::env::var("DEV_ASSETS_DIR")
        .ok()
        .filter(|_| !path.contains(".."))
        .and_then(|d| std::fs::read(std::path::Path::new(&d).join("static").join(&path)).ok());
    let found: Option<&[u8]> = match &disk {
        Some(b) => Some(b.as_slice()),
        None => STATIC.iter().find(|(n, _)| *n == path).map(|(_, b)| *b),
    };
    let Some(bytes) = found else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = match path.rsplit('.').next() {
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "application/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("ico") => "image/x-icon",
        Some("webp") => "image/webp",
        Some("woff2") => "font/woff2",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    let cache = if disk.is_some() { "no-store" } else { "public, max-age=86400" };
    ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache)], bytes.to_vec()).into_response()
}

pub async fn captcha(State(state): State<AppState>) -> Response {
    let (svg, token, _) = security::new_captcha(&state.cfg.app_secret);
    let cookie = format!(
        "{CAPTCHA_COOKIE}={token}; Path=/; Max-Age=600; HttpOnly; SameSite=Strict{}",
        if state.cfg.cookie_secure { "; Secure" } else { "" }
    );
    (
        [
            (header::CONTENT_TYPE, "image/svg+xml".to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (header::SET_COOKIE, cookie),
        ],
        svg,
    )
        .into_response()
}

async fn captcha_ok(state: &AppState, headers: &HeaderMap, answer: &str) -> bool {
    security::verify_captcha(&state.db, &state.cfg.app_secret, auth::cookie(headers, CAPTCHA_COOKIE).as_deref(), answer, state.cfg.captcha_disabled).await
}

fn clear_captcha(res: &mut Response) {
    res.headers_mut().append(header::SET_COOKIE, HeaderValue::from_static("wc_captcha=; Path=/; Max-Age=0; HttpOnly; SameSite=Strict"));
}

// ───────────── Sign in ─────────────

pub async fn login_page(State(state): State<AppState>, headers: HeaderMap, MaybeUser(u): MaybeUser) -> AppResult<Response> {
    if let Some(u) = u {
        return Ok(redirect(home_for(&u)));
    }
    let bootstrap_needed: bool = sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM user_roles WHERE role = 'direktur')").fetch_one(&state.db).await?;
    page(&state, &headers, None, "auth/login.html", context! { bootstrap_needed }).await
}

#[derive(Deserialize)]
pub struct LoginForm {
    email: String,
    password: String,
    remember: Option<String>,
    captcha: String,
}

pub async fn login(State(state): State<AppState>, headers: HeaderMap, Form(f): Form<LoginForm>) -> AppResult<Response> {
    let email = f.email.trim().to_lowercase();
    let ip = auth::client_ip(&headers);
    let window = 15 * 60;
    let ip_ok = security::rate_limit(&state.db, &format!("login-ip:{ip}"), 30, window).await;
    let email_ok = security::rate_limit(&state.db, &format!("login-email:{email}"), 8, window).await;
    if !ip_ok || !email_ok {
        return Err(AppError::flash("/auth", "Too many sign-in attempts. Wait 15 minutes and try again."));
    }
    if !captcha_ok(&state, &headers, &f.captcha).await {
        return Err(AppError::flash("/auth", "The security code is wrong or expired. Try the new code."));
    }
    let row: Option<(Uuid, Option<String>, bool, bool)> =
        sqlx::query_as("SELECT id, password_hash, account_enabled(id), totp_enabled_at IS NOT NULL FROM users WHERE email = $1").bind(&email).fetch_optional(&state.db).await?;
    let (id, hash, enabled, totp) = match row {
        Some((id, hash, enabled, totp)) => (Some(id), hash, enabled, totp),
        None => (None, None, false, false),
    };
    if !security::verify_password(f.password.clone(), hash.clone()).await {
        return Err(AppError::flash("/auth", "Wrong email or password."));
    }
    let id = id.expect("verified user has id");
    if !enabled {
        return Err(AppError::flash("/auth", "This account is disabled. Contact Wise Zone support."));
    }
    if hash.as_deref().map(security::needs_rehash).unwrap_or(false) {
        // Transparent upgrade of migrated bcrypt hashes to Argon2id.
        let new_hash = security::hash_password(f.password).await?;
        sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1").bind(id).bind(new_hash).execute(&state.db).await?;
    }
    let remember = f.remember.is_some();
    if totp {
        // Password is correct; the session is only created after the second factor.
        let pending = security::sign_token(&state.cfg.app_secret, &format!("2fa|{id}|{}", if remember { 1 } else { 0 }), 300);
        let mut res = redirect("/auth/2fa");
        res.headers_mut().append(
            header::SET_COOKIE,
            HeaderValue::from_str(&format!("{TWOFA_COOKIE}={pending}; Path=/auth; Max-Age=300; HttpOnly; SameSite=Strict{}", if state.cfg.cookie_secure { "; Secure" } else { "" })).unwrap(),
        );
        clear_captcha(&mut res);
        return Ok(res);
    }
    security::rate_reset(&state.db, &format!("login-email:{email}")).await;
    let mut res = finish_login(&state, &headers, id, remember).await?;
    clear_captcha(&mut res);
    Ok(res)
}

const TWOFA_COOKIE: &str = "wc_2fa";

async fn finish_login(state: &AppState, headers: &HeaderMap, id: Uuid, remember: bool) -> AppResult<Response> {
    let token = auth::create_session(&state.db, id, remember, headers).await?;
    let (level, divisions): (Option<String>, Vec<String>) = sqlx::query_as("SELECT staff_level, divisions FROM users WHERE id = $1").bind(id).fetch_one(&state.db).await?;
    let caps = auth::Caps::from_level(level.as_deref(), &divisions);
    let staff = level.is_some();
    let home = if !staff { "/user/dashboard" } else if caps.dashboard { "/backend/dashboard" } else { "/backend/wo" };
    let mut res = redirect(home);
    res.headers_mut().append(header::SET_COOKIE, HeaderValue::from_str(&auth::session_cookie(&token, remember, state.cfg.cookie_secure)).unwrap());
    res.headers_mut().append(header::SET_COOKIE, HeaderValue::from_static("wc_2fa=; Path=/auth; Max-Age=0; HttpOnly; SameSite=Strict"));
    Ok(res)
}

fn pending_2fa(state: &AppState, headers: &HeaderMap) -> Option<(Uuid, bool)> {
    let payload = security::verify_token(&state.cfg.app_secret, &auth::cookie(headers, TWOFA_COOKIE)?)?;
    let mut it = payload.split('|');
    (it.next()? == "2fa").then_some(())?;
    let id = Uuid::parse_str(it.next()?).ok()?;
    Some((id, it.next()? == "1"))
}

pub async fn twofa_page(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Response> {
    if pending_2fa(&state, &headers).is_none() {
        return Err(AppError::flash("/auth", "Sign in again to continue."));
    }
    page(&state, &headers, None, "auth/twofa.html", context! {}).await
}

#[derive(Deserialize)]
pub struct TwoFaForm {
    code: String,
}

pub async fn twofa(State(state): State<AppState>, headers: HeaderMap, Form(f): Form<TwoFaForm>) -> AppResult<Response> {
    let Some((id, remember)) = pending_2fa(&state, &headers) else {
        return Err(AppError::flash("/auth", "The sign-in step expired. Sign in again."));
    };
    if !security::rate_limit(&state.db, &format!("2fa:{id}"), 6, 15 * 60).await {
        return Err(AppError::flash("/auth", "Too many wrong codes. Wait 15 minutes and sign in again."));
    }
    let (secret, last, enabled): (Option<String>, Option<i64>, bool) =
        sqlx::query_as("SELECT totp_secret, totp_last_step, account_enabled(id) FROM users WHERE id = $1 AND totp_enabled_at IS NOT NULL")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::flash("/auth", "Sign in again to continue."))?;
    if !enabled {
        return Err(AppError::flash("/auth", "This account is disabled. Contact Wise Zone support."));
    }
    let code = f.code.trim();
    let ok = if code.chars().filter(|c| c.is_ascii_digit()).count() == 6 && code.len() <= 7 {
        match secret.as_deref().and_then(|s| security::totp_check(s, code, security::totp_step_now())) {
            // Each code works once (replay protection).
            Some(step) if last.map(|l| (step as i64) > l).unwrap_or(true) => {
                sqlx::query("UPDATE users SET totp_last_step = $2 WHERE id = $1").bind(id).bind(step as i64).execute(&state.db).await?;
                true
            }
            _ => false,
        }
    } else {
        let used = sqlx::query("UPDATE user_recovery_codes SET used_at = now() WHERE user_id = $1 AND code_hash = $2 AND used_at IS NULL")
            .bind(id)
            .bind(sha256_hex(&security::normalize_recovery(code)))
            .execute(&state.db)
            .await?;
        if used.rows_affected() == 1 {
            audit(&state.db, Some(id), None, "2FA_RECOVERY_CODE_USED", "user", Some(id), None).await?;
        }
        used.rows_affected() == 1
    };
    if !ok {
        return Err(AppError::flash("/auth/2fa", "That code is not valid. Use the current 6-digit code or a recovery code."));
    }
    security::rate_reset(&state.db, &format!("2fa:{id}")).await;
    finish_login(&state, &headers, id, remember).await
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    auth::destroy_session(&state.db, &headers).await;
    let mut res = redirect_ok("/auth", "Signed out.");
    res.headers_mut().append(header::SET_COOKIE, HeaderValue::from_str(&auth::clear_session_cookie(state.cfg.cookie_secure)).unwrap());
    res
}

// ───────────── Password reset ─────────────

pub async fn forgot_page(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Response> {
    page(&state, &headers, None, "auth/forgot.html", context! { smtp => crate::settings::noreply_configured(&state) }).await
}

#[derive(Deserialize)]
pub struct ForgotForm {
    email: String,
    captcha: String,
}

/// Creates a 1-hour single-use reset token and emails it. Same response whether or not the email exists.
pub async fn issue_reset(state: &AppState, email: &str) -> AppResult<bool> {
    let user: Option<Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE email = $1 AND account_enabled(id)").bind(email).fetch_optional(&state.db).await?;
    let Some(user_id) = user else { return Ok(false) };
    let token = security::random_hex(32);
    sqlx::query("INSERT INTO password_resets (token_hash, user_id, expires_at) VALUES ($1, $2, now() + interval '1 hour')")
        .bind(sha256_hex(&token))
        .bind(user_id)
        .execute(&state.db)
        .await?;
    let link = format!("{}/reset-password?token={token}", state.cfg.app_url);
    // Kanvas e-reset.
    let body = format!(
        "# Atur Kata Sandi Baru\n\nKami menerima permintaan untuk mengatur ulang kata sandi akun {}.\n\n\
         [[Atur Kata Sandi Baru]] {link}\n\n\
         ~ Tautan berlaku 1 jam dan hanya bisa dipakai sekali. Jika bukan Anda, abaikan email ini; kata sandi tidak berubah.",
        crate::mail::one_line(email)
    );
    let en = format!(
        "# Set a New Password\n\nWe received a request to reset the password for {}.\n\n\
         [[Set a New Password]] {link}\n\n\
         ~ The link is valid for 1 hour and can be used once. If this was not you, ignore this email; your password stays the same.",
        crate::mail::one_line(email)
    );
    let body = crate::mail::bilingual(&body, &en);
    let out = crate::mail::Outgoing { mailbox: None, to: email, subject: &crate::mail::bilingual("[Wise Zone] Atur kata sandi baru", "[Wise Zone] Set a new password"), body, reply_to: None, attachment: None, actor: None, priority: 1 };
    match crate::mail::deliver(state, out).await {
        Ok(sent) => {
            if !sent {
                tracing::warn!(%email, "password reset link (SMTP disabled): {link}");
            }
            Ok(sent)
        }
        Err(e) => {
            tracing::error!(error = %e, "could not send reset email");
            Ok(false)
        }
    }
}

pub async fn forgot(State(state): State<AppState>, headers: HeaderMap, Form(f): Form<ForgotForm>) -> AppResult<Response> {
    let email = f.email.trim().to_lowercase();
    if !security::rate_limit(&state.db, &format!("reset-ip:{}", auth::client_ip(&headers)), 10, 3600).await {
        return Err(AppError::flash("/forgot-password", "Too many requests. Try again later."));
    }
    if !captcha_ok(&state, &headers, &f.captcha).await {
        return Err(AppError::flash("/forgot-password", "The security code is wrong or expired."));
    }
    if valid_email(&email) {
        issue_reset(&state, &email).await?;
    }
    let mut res = redirect_ok("/auth", "If that email has an account, a reset link is on its way.");
    clear_captcha(&mut res);
    Ok(res)
}

#[derive(Deserialize)]
pub struct TokenQuery {
    token: Option<String>,
}

async fn reset_user(state: &AppState, token: &str) -> AppResult<Option<Uuid>> {
    if token.len() != 64 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(None);
    }
    Ok(sqlx::query_scalar("SELECT user_id FROM password_resets WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now()")
        .bind(sha256_hex(token))
        .fetch_optional(&state.db)
        .await?)
}

pub async fn reset_page(State(state): State<AppState>, headers: HeaderMap, Query(q): Query<TokenQuery>) -> AppResult<Response> {
    let token = q.token.unwrap_or_default();
    let valid = reset_user(&state, &token).await?.is_some();
    page(&state, &headers, None, "auth/reset.html", context! { token, valid }).await
}

#[derive(Deserialize)]
pub struct ResetForm {
    token: String,
    password: String,
    confirm: String,
}

pub async fn reset(State(state): State<AppState>, Form(f): Form<ResetForm>) -> AppResult<Response> {
    let back = format!("/reset-password?token={}", f.token);
    if let Some(m) = crate::util::password_problem(&f.password) {
        return Err(AppError::flash(back, m));
    }
    if f.password != f.confirm {
        return Err(AppError::flash(back, "Passwords do not match."));
    }
    let Some(user_id) = reset_user(&state, &f.token).await? else {
        return Err(AppError::flash("/forgot-password", "This reset link is invalid or expired. Request a new one."));
    };
    let hash = security::hash_password(f.password).await?;
    let mut tx = state.db.begin().await?;
    let used = sqlx::query("UPDATE password_resets SET used_at = now() WHERE token_hash = $1 AND used_at IS NULL")
        .bind(sha256_hex(&f.token))
        .execute(&mut *tx)
        .await?;
    if used.rows_affected() != 1 {
        return Err(AppError::flash("/forgot-password", "This reset link was already used."));
    }
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1").bind(user_id).bind(&hash).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1").bind(user_id).execute(&mut *tx).await?;
    audit(&mut *tx, Some(user_id), None, "PASSWORD_RESET", "user", Some(user_id), None).await?;
    tx.commit().await?;
    Ok(redirect_ok("/auth", "Password updated. Sign in with your new password."))
}

// ───────────── Invitation-only registration (KYC) ─────────────

#[derive(sqlx::FromRow)]
struct Invite {
    id: Uuid,
    email: String,
    customer_type: String,
    display_name: String,
    phone: Option<String>,
    prospect_id: Option<Uuid>,
    accepted: bool,
    revoked: bool,
    expired: bool,
}

async fn find_invite(state: &AppState, token: &str) -> AppResult<Result<Invite, &'static str>> {
    if token.len() != 64 || !token.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
        return Ok(Err("Access to the Wise Zone portal is by invitation only."));
    }
    let inv: Option<Invite> = sqlx::query_as(
        "SELECT id, email, customer_type::text AS customer_type, display_name, phone, prospect_id,
                accepted_at IS NOT NULL AS accepted, revoked_at IS NOT NULL AS revoked, expires_at < now() AS expired
         FROM client_invitations WHERE token_hash = $1",
    )
    .bind(sha256_hex(token))
    .fetch_optional(&state.db)
    .await?;
    Ok(match inv {
        None => Err("This invitation link is not valid."),
        Some(i) if i.revoked => Err("This invitation link is not valid."),
        Some(i) if i.accepted => Err("This invitation has already been used. Please sign in."),
        Some(i) if i.expired => Err("This invitation has expired. Ask our team for a new one."),
        Some(i) => Ok(i),
    })
}

/// Invitees have no account yet: the invitation pages are Indonesian unless they picked a language.
fn invitee_headers(mut headers: HeaderMap) -> HeaderMap {
    if crate::auth::cookie(&headers, crate::i18n::LANG_COOKIE).is_none() {
        let old = headers.get(axum::http::header::COOKIE).and_then(|v| v.to_str().ok()).map(|v| format!("{v}; ")).unwrap_or_default();
        if let Ok(v) = format!("{old}{}=id", crate::i18n::LANG_COOKIE).parse() {
            headers.insert(axum::http::header::COOKIE, v);
        }
    }
    headers
}

pub async fn register_page(State(state): State<AppState>, headers: HeaderMap, Query(q): Query<TokenQuery>) -> AppResult<Response> {
    let token = q.token.unwrap_or_default();
    let headers = invitee_headers(headers);
    match find_invite(&state, &token).await? {
        Err(error) => page(&state, &headers, None, "auth/invite_invalid.html", context! { error }).await,
        Ok(inv) => {
            page(
                &state,
                &headers,
                None,
                "auth/register.html",
                context! { token, email => inv.email, ctype => inv.customer_type, display_name => inv.display_name, phone => inv.phone },
            )
            .await
        }
    }
}

struct Contact {
    name: String,
    email: String,
    phone: Option<String>,
    position: Option<String>,
}

fn validate_registration(f: &FormData, ctype: &str) -> Result<(), String> {
    let pw = f.fields.get("password").cloned().unwrap_or_default();
    if let Some(m) = crate::util::password_problem(&pw) {
        return Err(m.into());
    }
    if pw != f.fields.get("confirm").cloned().unwrap_or_default() {
        return Err("Passwords do not match.".into());
    }
    let phone_key = if ctype == "ENT" { "company_phone" } else { "phone" };
    if !crate::util::valid_phone(&f.text(phone_key)) {
        return Err("Enter a valid phone number.".into());
    }
    let mut checks: Vec<(&str, usize, &str)> = Vec::new();
    if ctype == "ENT" {
        checks.extend([
            ("company_name", 200, "Company name is required."),
            ("npwp_number", 20, "NPWP is required."),
            ("address", 300, "Company address is required."),
            ("city", 80, "City is required."),
            ("province", 80, "Province is required."),
            ("postal_code", 10, "Postal code is required."),
            ("business_type", 120, "Business type is required."),
            ("website", 200, "Website is required."),
            ("org_level", 40, "Organisation level is required."),
            ("director_name", 160, "Director name is required."),
            ("director_ktp_number", 16, "Director KTP number is required."),
            ("director_birth_place", 80, "Place of birth is required."),
            ("director_ktp_address", 300, "KTP address is required."),
            ("director_position", 80, "Position is required."),
                        ("billing_address", 300, "Billing address is required."),
        ]);
        if !valid_email(&f.text("director_email")) || !crate::util::valid_phone(&f.text("director_phone")) {
            return Err("Enter a valid phone number and email for the person in charge.".into());
        }
        if crate::util::clean_npwp(&f.text("npwp_number")).is_none() {
            return Err("NPWP must be 15 or 16 digits.".into());
        }
        for p in ["billing", "admin", "legal", "tech"] {
            if f.opt(&format!("{p}_same")).is_some() {
                continue;
            }
            let name = f.text(&format!("{p}_name"));
            if name.is_empty() || name.chars().count() > 120 || !valid_email(&f.text(&format!("{p}_email"))) || !crate::util::valid_phone(&f.text(&format!("{p}_phone"))) {
                return Err("Fill in the name, mobile number and email of every contact.".into());
            }
        }
        if f.date("director_birth_date").is_none() {
            return Err("Date of birth is required.".into());
        }
        // Verifikasi Dasar wajib (KTP + NPWP); Verifikasi Lanjutan boleh menyusul.
        for d in ["KTP_DIRECTOR", "NPWP"] {
            if f.file(d).is_none() {
                return Err("Upload the KTP of the person in charge and the company NPWP.".into());
            }
        }
        let amend_none = f.opt("no_akta_perubahan").is_some();
        for (file, prefix) in [("AKTA", "akta_pendirian"), ("AKTA_PERUBAHAN", "akta_perubahan")] {
            if file == "AKTA_PERUBAHAN" && amend_none {
                continue;
            }
            let filled = [f.opt(&format!("{prefix}_no")).is_some(), f.date(&format!("{prefix}_date")).is_some(), f.opt(&format!("{prefix}_notary")).is_some()];
            if f.file(file).is_some() && filled.iter().any(|x| !x) {
                return Err("Fill in the deed number, date and notary for each deed you upload.".into());
            }
        }
    } else {
        checks.extend([
            ("full_name", 160, "Full name is required."),
            ("brand_name", 160, "Brand name is required."),
            ("ktp_number", 16, "KTP number is required."),
            ("director_birth_place", 80, "Place of birth is required."),
            ("director_ktp_address", 300, "KTP address is required."),
        ]);
        if f.date("director_birth_date").is_none() {
            return Err("Date of birth is required.".into());
        }
        if f.file("KTP").is_none() {
            return Err("Upload your KTP.".into());
        }
        // Setiap kontak diisi, atau dicentang sama dengan penanggung jawab.
        for p in ["billing", "admin", "legal", "tech"] {
            if f.opt(&format!("{p}_same")).is_some() {
                continue;
            }
            let name = f.text(&format!("{p}_name"));
            if name.is_empty() || name.chars().count() > 120 || !valid_email(&f.text(&format!("{p}_email"))) || !crate::util::valid_phone(&f.text(&format!("{p}_phone"))) {
                return Err("Fill in the name, mobile number and email of every contact.".into());
            }
        }
    }
    for (k, max, msg) in checks {
        let v = f.text(k);
        if v.is_empty() || v.chars().count() > max {
            return Err(msg.into());
        }
    }
    let today = chrono::Utc::now().date_naive();
    for (k, v) in &f.fields {
        // Contacts copied from the person in charge are not filled in by hand.
        if k.split_once('_').is_some_and(|(p, _)| f.opt(&format!("{p}_same")).is_some() && ["billing_name", "billing_phone", "billing_position", "admin_name", "admin_phone", "admin_position", "legal_name", "legal_phone", "legal_position", "tech_name", "tech_phone", "tech_position"].contains(&k.as_str())) {
            continue;
        }
        if let Some(m) = crate::util::field_problem(k, v) {
            return Err(m.into());
        }
    }
    if f.date("director_birth_date").is_some_and(|d| today.years_since(d).is_none_or(|y| y < 17)) {
        return Err("The person in charge must be at least 17 years old.".into());
    }
    if ["akta_pendirian_date", "akta_perubahan_date", "kemenkumham_sk_date"].iter().any(|k| f.date(k).is_some_and(|d| d > today)) {
        return Err("The date cannot be in the future.".into());
    }
    let allowed: &[&str] = if ctype == "ENT" { &["AKTA", "AKTA_PERUBAHAN", "KTP_DIRECTOR", "NPWP", "NIB", "SK_KEMENKUMHAM"] } else { &["KTP"] };
    for file in &f.files {
        if !allowed.contains(&file.field.as_str()) {
            return Err("Unexpected document field.".into());
        }
        crate::storage::validate(&file.file_name, &file.bytes).and_then(|k| crate::storage::check_doc_kind(&file.field, k))?;
    }
    Ok(())
}

pub async fn register(State(state): State<AppState>, headers: HeaderMap, Query(q): Query<TokenQuery>, mp: Multipart) -> AppResult<Response> {
    let headers = invitee_headers(headers);
    let token = q.token.unwrap_or_default();
    let back = format!("/register?token={token}");
    if !security::rate_limit(&state.db, &format!("register-ip:{}", auth::client_ip(&headers)), 10, 3600).await {
        return Err(AppError::flash(back, "Too many attempts. Try again later."));
    }
    let f = read_multipart(mp, &back).await?;
    if !captcha_ok(&state, &headers, &f.text("captcha")).await {
        return Err(AppError::flash(back, "The security code is wrong or expired."));
    }
    let inv = match find_invite(&state, &token).await? {
        Ok(i) => i,
        Err(msg) => return Err(AppError::flash(back, msg)),
    };
    let ctype = inv.customer_type.clone();
    validate_registration(&f, &ctype).map_err(|m| AppError::flash(&back, m))?;

    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE email = $1)").bind(&inv.email).fetch_one(&state.db).await?;
    if exists {
        return Err(AppError::flash(back, "This email is already registered. Please sign in."));
    }

    let user_id = Uuid::new_v4();
    let mut saved: Vec<String> = Vec::new();
    let mut docs = Vec::new();
    for file in &f.files {
        match state.storage.save(user_id, file).await {
            Ok(s) => {
                saved.push(s.path.clone());
                docs.push((file.field.clone(), s, clean_name(&file.file_name)));
            }
            Err(msg) => {
                state.storage.remove_all(&saved).await;
                return Err(AppError::flash(back, msg));
            }
        }
    }
    let hash = security::hash_password(f.text("password")).await?;

    let result: AppResult<String> = async {
        let mut tx = state.db.begin().await?;
        let accepted = sqlx::query(
            "UPDATE client_invitations SET accepted_at = now() WHERE id = $1 AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at > now()",
        )
        .bind(inv.id)
        .execute(&mut *tx)
        .await?;
        if accepted.rows_affected() != 1 {
            return Err(AppError::flash(&back, "This invitation is no longer valid."));
        }
        let display = if ctype == "ENT" { f.text("company_name") } else { f.text("full_name") };
        sqlx::query("INSERT INTO users (id, email, password_hash, full_name, self_registered) VALUES ($1,$2,$3,$4,true)")
            .bind(user_id)
            .bind(&inv.email)
            .bind(&hash)
            .bind(&display)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO user_roles (user_id, role) VALUES ($1, 'client')").bind(user_id).execute(&mut *tx).await?;
        let ent = ctype == "ENT";
        let pick = |k: &str| if ent { f.opt(k) } else { None };
        let pick_ind = |k: &str| if !ent { f.opt(k) } else { None };
        let d = |k: &str| if ent { f.date(k) } else { None };
        let (customer_id, code): (Uuid, String) = sqlx::query_as(
            "INSERT INTO customers (user_id, customer_code, customer_type, company_name, npwp_number, nib_number, kemenkumham_sk,
                                    director_name, director_ktp_number, full_name, ktp_number, verified_email, phone,
                                    address, city, province, postal_code, business_type, website, company_group, org_level, billing_address,
                                    director_birth_place, director_birth_date, director_ktp_address, director_position, director_phone, director_email,
                                    akta_pendirian_no, akta_pendirian_date, akta_pendirian_notary, no_akta_perubahan,
                                    akta_perubahan_no, akta_perubahan_date, akta_perubahan_notary, kemenkumham_sk_date, brand_name)
             VALUES ($1, 'AUTO', $2::customer_type, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12,
                     $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, $29, $30, $31, $32, $33, $34, $35, $36)
             RETURNING id, customer_code",
        )
        .bind(user_id)
        .bind(&ctype)
        .bind(pick("company_name"))
        .bind(pick("npwp_number").and_then(|n| crate::util::clean_npwp(&n)))
        .bind(pick("nib_number"))
        .bind(pick("kemenkumham_sk"))
        .bind(pick("director_name"))
        .bind(pick("director_ktp_number"))
        .bind(pick_ind("full_name"))
        .bind(pick_ind("ktp_number"))
        .bind(&inv.email)
        .bind(if ent { f.text("company_phone").trim().to_string() } else { crate::util::intl_phone(&f.text("phone")) })
        .bind(pick("address").or_else(|| pick_ind("director_ktp_address")))
        .bind(pick("city"))
        .bind(pick("province"))
        .bind(pick("postal_code"))
        .bind(pick("business_type"))
        .bind(pick("website"))
        .bind(pick("company_group"))
        .bind(pick("org_level"))
        .bind(pick("billing_address"))
        .bind(f.opt("director_birth_place"))
        .bind(f.date("director_birth_date"))
        .bind(f.opt("director_ktp_address"))
        .bind(pick("director_position"))
        .bind(pick("director_phone").map(|p| crate::util::intl_phone(&p)))
        .bind(pick("director_email").map(|e| e.to_lowercase()))
        .bind(pick("akta_pendirian_no"))
        .bind(d("akta_pendirian_date"))
        .bind(pick("akta_pendirian_notary"))
        .bind(ent && f.opt("no_akta_perubahan").is_some())
        .bind(pick("akta_perubahan_no"))
        .bind(d("akta_perubahan_date"))
        .bind(pick("akta_perubahan_notary"))
        .bind(d("kemenkumham_sk_date"))
        .bind(pick_ind("brand_name"))
        .fetch_one(&mut *tx)
        .await?;
        for (doc_type, s, name) in &docs {
            sqlx::query(
                "INSERT INTO legal_documents (customer_id, doc_type, storage_path, original_name, mime_type, file_size) VALUES ($1, $2::legal_doc_type, $3, $4, $5, $6)",
            )
            .bind(customer_id)
            .bind(doc_type)
            .bind(&s.path)
            .bind(name)
            .bind(s.kind.mime())
            .bind(s.size)
            .execute(&mut *tx)
            .await?;
        }
        let contacts: Vec<(&str, Contact)> = if ent {
            [("BILLING", "billing"), ("ADMIN", "admin"), ("LEGAL", "legal"), ("TECHNICAL", "tech")]
                .into_iter()
                .map(|(kind, p)| {
                    // "Sama dengan penanggung jawab" menyalin data penanggung jawab.
                    let from = if f.opt(&format!("{p}_same")).is_some() { "director" } else { p };
                    let k = |x: &str| format!("{from}_{x}");
                    (kind, Contact { name: f.text(&k("name")), email: f.text(&k("email")).to_lowercase(), phone: f.opt(&k("phone")).map(|v| crate::util::intl_phone(&v)), position: f.opt(&k("position")) })
                })
                .collect()
        } else {
            [("BILLING", "billing"), ("ADMIN", "admin"), ("LEGAL", "legal"), ("TECHNICAL", "tech")]
                .into_iter()
                .map(|(kind, p)| {
                    let c = if f.opt(&format!("{p}_same")).is_some() {
                        Contact { name: f.text("full_name"), email: inv.email.clone(), phone: Some(crate::util::intl_phone(&f.text("phone"))), position: Some("Owner".into()) }
                    } else {
                        let k = |x: &str| f.text(&format!("{p}_{x}"));
                        Contact { name: k("name"), email: k("email").to_lowercase(), phone: Some(crate::util::intl_phone(&k("phone"))), position: None }
                    };
                    (kind, c)
                })
                .collect()
        };
        for (t, c) in contacts {
            sqlx::query("INSERT INTO customer_contacts (customer_id, contact_type, name, email, phone, position) VALUES ($1, $2::contact_type, $3, $4, $5, $6)")
                .bind(customer_id)
                .bind(t)
                .bind(c.name.chars().take(120).collect::<String>())
                .bind(c.email)
                .bind(c.phone.map(|p| p.chars().take(32).collect::<String>()))
                .bind(c.position.map(|p| p.chars().take(120).collect::<String>()))
                .execute(&mut *tx)
                .await?;
        }
        // Registration from an accepted quotation: the prospect becomes this customer and its quotations follow.
        if let Some(pid) = inv.prospect_id {
            sqlx::query("UPDATE prospects SET status = 'CONVERTED', customer_id = $2, updated_at = now() WHERE id = $1").bind(pid).bind(customer_id).execute(&mut *tx).await?;
            sqlx::query("UPDATE billing_documents SET customer_id = $2 WHERE prospect_id = $1 AND customer_id IS NULL").bind(pid).bind(customer_id).execute(&mut *tx).await?;
            sqlx::query("UPDATE billing_attachments a SET customer_id = $2 FROM billing_documents d WHERE d.id = a.document_id AND d.prospect_id = $1 AND a.customer_id IS NULL")
                .bind(pid)
                .bind(customer_id)
                .execute(&mut *tx)
                .await?;
        }
        audit(
            &mut *tx,
            Some(user_id),
            Some(&inv.email),
            "customer.registered",
            "customer",
            Some(customer_id),
            Some(serde_json::json!({ "customer_code": code, "customer_type": ctype })),
        )
        .await?;
        tx.commit().await?;
        // Jaring kedua: NPWP sama dengan pelanggan lain → pendaftaran tetap masuk, C level dan Direktur diminta mengecek.
        if ent {
            super::am::flag_npwp(&state.db, customer_id, &display).await?;
        }
        Ok(code)
    }
    .await;

    match result {
        Ok(code) => page(&state, &headers, None, "auth/register_done.html", context! { code }).await,
        Err(e) => {
            state.storage.remove_all(&saved).await;
            if e.is_unique_violation() {
                return Err(AppError::flash(back, "This email is already registered. Please sign in."));
            }
            Err(e)
        }
    }
}
