//! Superuser settings page: company letterhead, offices, payment accounts and payment terms.

use crate::auth::Superuser;
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::render::page;
use crate::security::valid_email;
use crate::settings::{seal_secret, CompanySettings, Mailbox, Maintenance, Office, SmtpProfile, SmtpProfiles};
use crate::state::AppState;
use crate::util::{audit, len_between};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum_extra::extract::Form;
use minijinja::context;
use serde::Deserialize;

const BACK: &str = "/backend/settings";

#[derive(serde::Deserialize, Default)]
pub struct QueueFilter {
    status: Option<String>,
    q: Option<String>,
}

pub async fn show(
    State(state): State<AppState>,
    headers: HeaderMap,
    Superuser(user): Superuser,
    axum::extract::Query(qf): axum::extract::Query<QueueFilter>,
    axum::extract::Query(pq): axum::extract::Query<super::paging::PageQuery>,
) -> AppResult<Response> {
    use super::paging::Col;
    let s = CompanySettings::load(&state.db, &state.cfg).await?;
    let updated: Option<(chrono::DateTime<chrono::Utc>, Option<String>)> = sqlx::query_as(
        "SELECT a.updated_at, u.full_name FROM app_settings a LEFT JOIN users u ON u.id = a.updated_by WHERE a.key = 'company'",
    )
    .fetch_optional(&state.db)
    .await?;
    // Mailbox SMTP accounts (passwords never sent back) and the no-reply server from the environment.
    let profiles = SmtpProfiles::load(&state.db).await?;
    let mailboxes: Vec<minijinja::Value> = Mailbox::ALL
        .into_iter()
        .map(|m| {
            let p = profiles.get(m).cloned().unwrap_or_default();
            let active = profiles.own(m, &s, &state.cfg.app_secret).is_some();
            context! { key => m.key(), address => m.address(&s), enabled => p.enabled, host => p.host, port => if p.port == 0 { 587 } else { p.port },
                       security => if p.security.is_empty() { "starttls".to_string() } else { p.security }, username => p.username,
                       has_password => !p.password_enc.is_empty(), saved_pw => !p.password_enc.is_empty(), active }
        })
        .collect();
    let noreply = state.cfg.smtp.as_ref().map(|e| context! { host => e.host, port => e.port, from => e.from });
    #[derive(serde::Serialize, sqlx::FromRow)]
    struct QueueRow {
        to_addr: String,
        subject: String,
        mailbox: Option<String>,
        via: Option<String>,
        status: String,
        attempts: i32,
        last_error: Option<String>,
        created_at: chrono::DateTime<chrono::Utc>,
        sent_at: Option<chrono::DateTime<chrono::Utc>>,
    }
    // Email queue: filter by status and search, sorted and paged.
    let status = qf.status.as_deref().map(str::to_uppercase).filter(|s| ["QUEUED", "FAILED", "SENT"].contains(&s.as_str()));
    let search = qf.q.unwrap_or_default().trim().to_lowercase();
    const WHERE: &str = "WHERE ($1::text IS NULL OR status = $1) AND ($2 = '' OR lower(to_addr || ' ' || subject) LIKE '%' || $2 || '%')";
    let total: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM email_outbox {WHERE}")).bind(&status).bind(&search).fetch_one(&state.db).await?;
    const COLS: &[Col] = &[
        Col { key: "time", sql: "created_at" },
        Col { key: "to", sql: "lower(to_addr)" },
        Col { key: "subject", sql: "lower(subject)" },
        Col { key: "account", sql: "coalesce(via, mailbox, 'no-reply')" },
        Col { key: "status", sql: "status" },
    ];
    let order = pq.order(COLS);
    let filters = [("status", status.as_deref().unwrap_or("")), ("q", search.as_str())];
    let (limit, offset, qpager) = pq.pager(total, &order, &filters, "#email-queue");
    let queue: Vec<QueueRow> = sqlx::query_as(&format!(
        "SELECT to_addr, subject, mailbox, via, status, attempts, last_error, created_at, sent_at FROM email_outbox {WHERE} ORDER BY {} LIMIT $3 OFFSET $4",
        order.clause("id DESC")
    ))
    .bind(&status)
    .bind(&search)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.db)
    .await?;
    let counts: Vec<(String, i64)> = sqlx::query_as("SELECT status, count(*) FROM email_outbox GROUP BY status").fetch_all(&state.db).await?;
    let count_of = |k: &str| counts.iter().find(|c| c.0 == k).map(|c| c.1).unwrap_or(0);
    let qcounts = context! { all => counts.iter().map(|c| c.1).sum::<i64>(), queued => count_of("QUEUED"), failed => count_of("FAILED"), sent => count_of("SENT") };
    let queued: i64 = sqlx::query_scalar("SELECT count(*) FROM email_outbox WHERE status = 'QUEUED'").fetch_one(&state.db).await?;
    let interval_secs = profiles.interval_secs;
    // Always offer three office rows on the form.
    let mut offices = s.offices.clone();
    offices.resize(3, Office { label: String::new(), address: String::new() });
    let quote_terms = super::quote_terms::load_all(&state.db).await?;
    let maintenance = Maintenance::load(&state.db).await?;
    page(
        &state,
        &headers,
        Some(&user),
        "staff/settings.html",
        context! { title => "Company Settings", subtitle => "Letterhead, payment accounts and payment terms", phones => s.phone.split('/').map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect::<Vec<_>>(), s, offices,
                   updated_at => updated.as_ref().map(|u| u.0), updated_by => updated.and_then(|u| u.1), mailboxes, noreply, queue, queued, interval_secs, qpager, qcounts, qstatus => status, qsearch_enc => super::paging::encode(&search), qsearch => search, quote_terms, terms_back => "/backend/settings", maintenance },
    )
    .await
}

#[derive(Deserialize)]
pub struct SettingsForm {
    #[serde(default)]
    phone: String,
    #[serde(default)]
    phone1: String,
    #[serde(default)]
    phone2: String,
    #[serde(default)]
    phone3: String,
    #[serde(default)]
    phone4: String,
    email_billing: String,
    #[serde(default)]
    email_sales: String,
    #[serde(default)]
    email_finance: String,
    #[serde(default)]
    email_procurement: String,
    #[serde(default)]
    email_legal: String,
    website: String,
    #[serde(default)]
    npwp: String,
    #[serde(default)]
    legal_name: String,
    #[serde(default)]
    peering_asn: String,
    #[serde(default)]
    interconnect_points: String,
    #[serde(default)]
    partner_bhp_pct: String,
    #[serde(default)]
    partner_uso_pct: String,
    #[serde(default)]
    noc_phone: String,
    #[serde(default)]
    noc_email: String,
    #[serde(default)]
    escalation: String,
    #[serde(default)]
    office_label: Vec<String>,
    #[serde(default)]
    office_address: Vec<String>,
    #[serde(default)]
    payment_info: String,
    #[serde(default)]
    payment_info_personal: String,
    due_cloud: String,
    due_network: String,
    due_managed: String,
    due_merged: String,
}

fn days(v: &str) -> Option<i64> {
    v.trim().parse::<i64>().ok().filter(|d| (1..=90).contains(d))
}

fn tidy(s: &str) -> String {
    s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

pub async fn save(State(state): State<AppState>, Superuser(user): Superuser, Form(mut f): Form<SettingsForm>) -> AppResult<Response> {
    // One input per number (phone1..phone4); stored as one string joined by " / ".
    let parts: Vec<String> = [&f.phone1, &f.phone2, &f.phone3, &f.phone4].iter().map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|p| !p.is_empty()).collect();
    if !parts.is_empty() {
        f.phone = parts.join(" / ");
    }
    let bad = |m: &str| AppError::flash(BACK, m.to_string());
    if !len_between(&f.phone, 3, 100) || !valid_email(f.email_billing.trim()) || !len_between(&f.website, 3, 100) {
        return Err(bad("Phone, billing email and website are required."));
    }
    let optional_email = |v: &str| v.trim().is_empty() || valid_email(v.trim());
    if !optional_email(&f.email_sales) || !optional_email(&f.email_finance) || !optional_email(&f.email_procurement) || !optional_email(&f.email_legal) {
        return Err(bad("Enter valid sales, finance and procurement emails, or leave them empty."));
    }
    let npwp = f.npwp.trim().to_string();
    if npwp.chars().count() > 30 || !npwp.chars().all(|c| c.is_ascii_digit() || ".- ".contains(c)) {
        return Err(bad("NPWP may only contain digits, dots and dashes."));
    }
    let (legal_name, peering_asn) = (f.legal_name.split_whitespace().collect::<Vec<_>>().join(" "), f.peering_asn.trim().to_uppercase());
    if legal_name.chars().count() > 120 || peering_asn.chars().count() > 60 {
        return Err(bad("The company name or peering ASN is too long."));
    }
    let interconnect_points = f.interconnect_points.trim().to_string();
    if interconnect_points.chars().count() > 200 {
        return Err(bad("The interconnection point list is too long."));
    }
    let (partner_bhp_pct, partner_uso_pct) = (f.partner_bhp_pct.trim().to_string(), f.partner_uso_pct.trim().to_string());
    if !crate::settings::valid_pct(&partner_bhp_pct) || !crate::settings::valid_pct(&partner_uso_pct) {
        return Err(bad("BHP and USO are percentages from 0 to 100."));
    }
    let mut offices = Vec::new();
    for (label, address) in f.office_label.iter().zip(f.office_address.iter()).take(3) {
        // Keep the line breaks typed by the user (they are printed as is), at most four lines.
        let rows: Vec<String> = address.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
        let (label, address) = (label.trim(), rows.join("\n"));
        if rows.len() > 4 {
            return Err(bad("An office address fits at most four lines."));
        }
        if label.is_empty() && address.is_empty() {
            continue;
        }
        if !len_between(label, 1, 40) || !len_between(&address, 5, 300) {
            return Err(bad("Each office needs a name and an address."));
        }
        offices.push(Office { label: label.to_string(), address });
    }
    if offices.is_empty() {
        return Err(bad("Add at least one office."));
    }
    let (payment_info, payment_info_personal) = (tidy(&f.payment_info), tidy(&f.payment_info_personal));
    if payment_info.chars().count() > 1000 || payment_info_personal.chars().count() > 1000 {
        return Err(bad("Payment instructions are too long."));
    }
    let (Some(due_cloud), Some(due_network), Some(due_managed), Some(due_merged)) =
        (days(&f.due_cloud), days(&f.due_network), days(&f.due_managed), days(&f.due_merged))
    else {
        return Err(bad("Payment terms must be between 1 and 90 days."));
    };
    let (noc_phone, escalation) = (f.noc_phone.trim().to_string(), tidy(&f.escalation));
    if !optional_email(&f.noc_email) || noc_phone.chars().count() > 60 || escalation.chars().count() > 800 || escalation.lines().count() > 6 {
        return Err(bad("Check the fault contacts: a valid email and at most six escalation levels."));
    }
    let new = CompanySettings {
        phone: f.phone.trim().to_string(),
        email_billing: f.email_billing.trim().to_lowercase(),
        email_sales: f.email_sales.trim().to_lowercase(),
        email_finance: f.email_finance.trim().to_lowercase(),
        email_procurement: f.email_procurement.trim().to_lowercase(),
        email_legal: f.email_legal.trim().to_lowercase(),
        website: f.website.trim().to_string(),
        npwp,
        legal_name,
        peering_asn,
        interconnect_points,
        partner_bhp_pct,
        partner_uso_pct,
        noc_phone,
        noc_email: f.noc_email.trim().to_lowercase(),
        escalation,
        offices,
        payment_info,
        payment_info_personal,
        due_cloud,
        due_network,
        due_managed,
        due_merged,
    };
    let old = CompanySettings::load(&state.db, &state.cfg).await?;
    new.save(&state.db, user.id).await?;
    // Record which sections changed, never the account numbers themselves.
    let changed: Vec<&str> = [
        ("contacts", old.phone != new.phone || old.email_billing != new.email_billing || old.email_sales != new.email_sales || old.email_finance != new.email_finance || old.email_procurement != new.email_procurement || old.email_legal != new.email_legal || old.website != new.website),
        ("npwp", old.npwp != new.npwp),
        ("fault_contacts", old.noc_phone != new.noc_phone || old.noc_email != new.noc_email || old.escalation != new.escalation),
        ("offices", old.offices != new.offices),
        ("payment_company", old.payment_info != new.payment_info),
        ("payment_personal", old.payment_info_personal != new.payment_info_personal),
        ("payment_terms", old.due_days(Some("CLOUD")) != due_cloud || old.due_days(Some("NETWORK")) != due_network || old.due_days(Some("MANAGED")) != due_managed || old.due_days(None) != due_merged),
    ]
    .into_iter()
    .filter_map(|(k, c)| c.then_some(k))
    .collect();
    audit(&state.db, Some(user.id), Some(&user.email), "settings.updated", "settings", None, Some(serde_json::json!({ "changed": changed }))).await?;
    Ok(redirect_ok(BACK, "Settings saved. New documents use them right away."))
}

#[derive(Deserialize)]
pub struct SmtpForm {
    enabled: Option<String>,
    #[serde(default)]
    host: String,
    #[serde(default)]
    port: String,
    #[serde(default)]
    security: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    clear_password: Option<String>,
}

/// Saves the SMTP account of one mailbox (billing, sales, finance or procurement). The password is encrypted and an
/// empty password field keeps the stored one. A mailbox that is off or not set up sends through no-reply.
pub async fn save_smtp(State(state): State<AppState>, Superuser(user): Superuser, Path(key): Path<String>, Form(f): Form<SmtpForm>) -> AppResult<Response> {
    let m = Mailbox::parse(&key).ok_or(AppError::NotFound)?;
    let back = format!("/backend/settings#smtp-{key}");
    let bad = |msg: &str| AppError::flash(&back, msg.to_string());
    let enabled = f.enabled.is_some();
    let host = f.host.trim().to_string();
    let port: u16 = f.port.trim().parse().unwrap_or(0);
    let security = f.security.trim().to_string();
    if enabled && (host.is_empty() || host.len() > 255 || host.contains(char::is_whitespace) || port == 0) {
        return Err(bad("Enter the SMTP host and port."));
    }
    if !security.is_empty() && !matches!(security.as_str(), "starttls" | "tls" | "none") {
        return Err(bad("Choose the connection security."));
    }
    if f.username.chars().count() > 255 || f.password.chars().count() > 255 {
        return Err(bad("Username or password is too long."));
    }
    let mut profiles = SmtpProfiles::load(&state.db).await?;
    let old = profiles.get(m).cloned().unwrap_or_default();
    let password_enc = if f.clear_password.is_some() {
        String::new()
    } else if !f.password.is_empty() {
        seal_secret(&state.cfg.app_secret, &f.password)
    } else {
        old.password_enc
    };
    let p = SmtpProfile {
        enabled,
        host,
        port: port.max(1),
        security: if security.is_empty() { "starttls".into() } else { security },
        username: f.username.trim().to_string(),
        password_enc,
    };
    let details = serde_json::json!({ "mailbox": key, "enabled": p.enabled, "host": p.host, "port": p.port, "password_changed": !f.password.is_empty() || f.clear_password.is_some() });
    profiles.set(m, Some(p));
    profiles.save(&state.db, user.id).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "settings.smtp", "settings", None, Some(details)).await?;
    Ok(redirect_ok(&back, if enabled { "Email account saved. Send a test email to check it." } else { "Email account turned off: its emails go out through no-reply." }))
}

/// Sends a test email to the signed-in superuser through one mailbox's own account.
pub async fn test_smtp(State(state): State<AppState>, Superuser(user): Superuser, Path(key): Path<String>) -> AppResult<Response> {
    let m = Mailbox::parse(&key).ok_or(AppError::NotFound)?;
    let back = format!("/backend/settings#smtp-{key}");
    let (smtp, via) = crate::settings::smtp_route(&state, Some(m)).await;
    if via != m.key() {
        return Err(AppError::flash(back, "This account is off or not set up, so its emails go out through no-reply."));
    }
    let body = format!("Halo {},\n\nIni email uji dari akun {} portal Wise Zone. Jika email ini sampai, pengaturan SMTP-nya sudah benar.\n\n— Wise Zone", user.full_name, m.key());
    let en = format!("Hello {},\n\nThis is a test email from the {} account of the Wise Zone portal. If it arrives, the SMTP settings are correct.\n\n— Wise Zone", user.full_name, m.key());
    let body = crate::mail::bilingual(&body, &en);
    // Tests skip the queue so the result (or the SMTP error) shows right away.
    match crate::mail::send_now(&state, smtp.as_ref(), via, &user.email, "Email uji Wise Zone / Wise Zone test email", body, (user.id, &user.email)).await {
        Ok(_) => Ok(redirect_ok(&back, &format!("Test email sent to {}.", user.email))),
        Err(e) => Err(AppError::flash(back, format!("Test email failed: {e}"))),
    }
}

#[derive(Deserialize)]
pub struct NoReplyTestForm {
    to: String,
}

/// Sends a test email through the no-reply server (SMTP_* in the server environment) to any address, bypassing the queue.
pub async fn test_noreply(State(state): State<AppState>, Superuser(user): Superuser, Form(f): Form<NoReplyTestForm>) -> AppResult<Response> {
    let back = "/backend/settings#smtp";
    let to = f.to.trim().to_lowercase();
    if !valid_email(&to) {
        return Err(AppError::flash(back, "Enter a valid email address."));
    }
    let Some(smtp) = state.cfg.smtp.clone() else {
        return Err(AppError::flash(back, "No-reply is not configured (SMTP_* in the server environment)."));
    };
    let body = format!("Halo,\n\nIni email uji dari server no-reply portal Wise Zone, dikirim oleh {}.\n\n— Wise Zone", user.email);
    let en = format!("Hello,\n\nThis is a test email from the Wise Zone portal no-reply server, sent by {}.\n\n— Wise Zone", user.email);
    let body = crate::mail::bilingual(&body, &en);
    match crate::mail::send_now(&state, Some(&smtp), "no-reply", &to, "Email uji no-reply Wise Zone / Wise Zone no-reply test", body, (user.id, &user.email)).await {
        Ok(_) => Ok(redirect_ok(back, &format!("Test email sent to {to}."))),
        Err(e) => Err(AppError::flash(back, format!("Test email failed: {e}"))),
    }
}

#[derive(Deserialize)]
pub struct IntervalForm {
    interval_secs: String,
}

#[derive(Deserialize)]
pub struct MaintenanceForm {
    on: Option<String>,
    #[serde(default)]
    until: String,
    #[serde(default)]
    note: String,
}

pub async fn save_maintenance(State(state): State<AppState>, Superuser(user): Superuser, Form(f): Form<MaintenanceForm>) -> AppResult<Response> {
    let m = Maintenance { on: f.on.is_some(), until: f.until.trim().to_string(), note: f.note.trim().to_string() };
    if m.on && !len_between(&m.until, 1, 40) {
        return Err(AppError::flash(BACK, "Fill in the estimated finish time.".to_string()));
    }
    if m.until.chars().count() > 40 || m.note.chars().count() > 200 {
        return Err(AppError::flash(BACK, "The finish time or note is too long.".to_string()));
    }
    m.save(&state.db, user.id).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "settings.maintenance", "settings", None, Some(serde_json::json!({ "on": m.on, "until": m.until }))).await?;
    Ok(redirect_ok(BACK, if m.on { "Maintenance mode is on." } else { "Maintenance mode is off." }))
}

/// Seconds between two emails from the same account (1–60).
pub async fn save_interval(State(state): State<AppState>, Superuser(user): Superuser, Form(f): Form<IntervalForm>) -> AppResult<Response> {
    let back = "/backend/settings#smtp";
    let secs: u64 = f.interval_secs.trim().parse().ok().filter(|s| (1..=60).contains(s)).ok_or_else(|| AppError::flash(back, "The interval must be between 1 and 60 seconds."))?;
    let mut profiles = SmtpProfiles::load(&state.db).await?;
    profiles.interval_secs = secs;
    profiles.save(&state.db, user.id).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "settings.email_interval", "settings", None, Some(serde_json::json!({ "seconds": secs }))).await?;
    Ok(redirect_ok(back, "Email sending speed saved."))
}


