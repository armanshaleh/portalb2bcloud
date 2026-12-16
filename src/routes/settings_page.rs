//! Superuser settings page: company letterhead, offices, payment accounts and payment terms.

use crate::auth::Superuser;
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::render::page;
use crate::security::valid_email;
use crate::settings::{CompanySettings, Office};
use crate::state::AppState;
use crate::util::{audit, len_between};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use axum_extra::extract::Form;
use minijinja::context;
use serde::Deserialize;

const BACK: &str = "/backend/settings";

pub async fn show(State(state): State<AppState>, headers: HeaderMap, Superuser(user): Superuser) -> AppResult<Response> {
    let s = CompanySettings::load(&state.db, &state.cfg).await?;
    let updated: Option<(chrono::DateTime<chrono::Utc>, Option<String>)> = sqlx::query_as(
        "SELECT a.updated_at, u.full_name FROM app_settings a LEFT JOIN users u ON u.id = a.updated_by WHERE a.key = 'company'",
    )
    .fetch_optional(&state.db)
    .await?;
    // Always offer three office rows on the form.
    let mut offices = s.offices.clone();
    offices.resize(3, Office { label: String::new(), address: String::new() });
    page(
        &state,
        &headers,
        Some(&user),
        "staff/settings.html",
        context! { title => "Company settings", subtitle => "Letterhead, payment accounts and payment terms", s, offices,
                   updated_at => updated.as_ref().map(|u| u.0), updated_by => updated.and_then(|u| u.1) },
    )
    .await
}

#[derive(Deserialize)]
pub struct SettingsForm {
    phone: String,
    email_billing: String,
    #[serde(default)]
    email_sales: String,
    #[serde(default)]
    email_finance: String,
    #[serde(default)]
    email_procurement: String,
    website: String,
    #[serde(default)]
    npwp: String,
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

pub async fn save(State(state): State<AppState>, Superuser(user): Superuser, Form(f): Form<SettingsForm>) -> AppResult<Response> {
    let bad = |m: &str| AppError::flash(BACK, m.to_string());
    if !len_between(&f.phone, 3, 100) || !valid_email(f.email_billing.trim()) || !len_between(&f.website, 3, 100) {
        return Err(bad("Phone, billing email and website are required."));
    }
    let optional_email = |v: &str| v.trim().is_empty() || valid_email(v.trim());
    if !optional_email(&f.email_sales) || !optional_email(&f.email_finance) || !optional_email(&f.email_procurement) {
        return Err(bad("Enter valid sales, finance and procurement emails, or leave them empty."));
    }
    let npwp = f.npwp.trim().to_string();
    if npwp.chars().count() > 30 || !npwp.chars().all(|c| c.is_ascii_digit() || ".- ".contains(c)) {
        return Err(bad("NPWP may only contain digits, dots and dashes."));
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
    let new = CompanySettings {
        phone: f.phone.trim().to_string(),
        email_billing: f.email_billing.trim().to_lowercase(),
        email_sales: f.email_sales.trim().to_lowercase(),
        email_finance: f.email_finance.trim().to_lowercase(),
        email_procurement: f.email_procurement.trim().to_lowercase(),
        website: f.website.trim().to_string(),
        npwp,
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
        ("contacts", old.phone != new.phone || old.email_billing != new.email_billing || old.email_sales != new.email_sales || old.email_finance != new.email_finance || old.email_procurement != new.email_procurement || old.website != new.website),
        ("npwp", old.npwp != new.npwp),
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
