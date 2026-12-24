//! S&K penawaran: 5 template bawaan (Cloud, Network General/Transit/KSO, Managed) yang isinya bisa diubah,
//! ditambah template tambahan per lini (`quote_term_templates`). Hanya C Level / Administrator / Direktur.
//! Kategori produk dapat diikat ke template; penawaran memakai template kategori produknya (lihat
//! `billing_pdf::sk_key_for`). Salinan S&K disimpan di penawaran saat disetujui.

use crate::auth::{CurrentUser, Staff};
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::render::page;
use crate::state::AppState;
use crate::util::{audit, len_between};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum_extra::extract::Form;
use chrono::{DateTime, Utc};
use minijinja::context;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const BUILTIN: [(&str, &str, &str); 5] =
    [("CLOUD", "CLOUD", "General"), ("NETWORK", "NETWORK", "General"), ("TRANSIT", "NETWORK", "Transit"), ("KSO", "NETWORK", "Internet Partnership"), ("MANAGED", "MANAGED", "General")];

pub fn can_edit(u: &CurrentUser) -> bool {
    u.is_superuser || u.caps.approve
}

fn guard(u: &CurrentUser) -> AppResult<()> {
    if can_edit(u) {
        Ok(())
    } else {
        Err(AppError::flash("/backend/dashboard", "Only C Level and the Director can change the quotation terms."))
    }
}

#[derive(Serialize)]
pub struct TemplateView {
    key: String,
    line: String,
    name: String,
    builtin: bool,
    custom: bool,
    points: Vec<String>,
    count: usize,
    updated_at: Option<DateTime<Utc>>,
    updated_by: Option<String>,
    categories: Vec<String>,
}

/// Every template, grouped by line in display order (built-ins first).
pub async fn load_all(db: &sqlx::PgPool) -> AppResult<Vec<TemplateView>> {
    let saved: Vec<(String, Vec<String>, DateTime<Utc>, Option<String>)> =
        sqlx::query_as("SELECT q.key, q.points, q.updated_at, NULLIF(u.full_name, '') FROM quote_terms q LEFT JOIN users u ON u.id = q.updated_by").fetch_all(db).await?;
    let extra: Vec<(Uuid, String, String, Vec<String>, DateTime<Utc>, Option<String>)> = sqlx::query_as(
        "SELECT t.id, t.service_line::text, t.name, t.points, t.updated_at, NULLIF(u.full_name, '')
         FROM quote_term_templates t LEFT JOIN users u ON u.id = t.updated_by ORDER BY t.service_line, lower(t.name)",
    )
    .fetch_all(db)
    .await?;
    let cats: Vec<(String, String, Option<Uuid>, String)> =
        sqlx::query_as("SELECT service_line::text, sk_template, sk_template_id, name FROM product_categories ORDER BY name").fetch_all(db).await?;
    let mut out = Vec::new();
    for line in ["CLOUD", "NETWORK", "MANAGED"] {
        for (key, l, name) in BUILTIN.iter().filter(|b| b.1 == line) {
            let s = saved.iter().find(|x| x.0 == *key);
            let points = s.map(|x| x.1.clone()).unwrap_or_else(|| super::billing_pdf::sk_default(key));
            let sub = match *key { "TRANSIT" => "TRANSIT", "KSO" => "KSO", _ => "GENERAL" };
            let categories = cats.iter().filter(|c| c.0 == *l && c.2.is_none() && c.1 == sub).map(|c| c.3.clone()).collect();
            out.push(TemplateView {
                key: key.to_string(),
                line: l.to_string(),
                name: name.to_string(),
                builtin: true,
                custom: s.is_some(),
                count: points.len(),
                points,
                updated_at: s.map(|x| x.2),
                updated_by: s.and_then(|x| x.3.clone()),
                categories,
            });
        }
        for t in extra.iter().filter(|t| t.1 == line) {
            out.push(TemplateView {
                key: t.0.to_string(),
                line: t.1.clone(),
                name: t.2.clone(),
                builtin: false,
                custom: true,
                count: t.3.len(),
                points: t.3.clone(),
                updated_at: Some(t.4),
                updated_by: t.5.clone(),
                categories: cats.iter().filter(|c| c.2 == Some(t.0)).map(|c| c.3.clone()).collect(),
            });
        }
    }
    Ok(out)
}

/// Standalone editor for C Level (the Administrator also has it as a tab in Settings).
pub async fn editor(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff) -> AppResult<Response> {
    guard(&user)?;
    let quote_terms = load_all(&state.db).await?;
    page(
        &state,
        &headers,
        Some(&user),
        "staff/quote_terms.html",
        context! { title => "Quotation Terms", subtitle => "Terms & conditions printed on quotations", quote_terms, terms_back => "/backend/quote-terms" },
    )
    .await
}

fn back_to(v: &str, key: &str) -> String {
    let base = if v == "/backend/settings" { "/backend/settings" } else { "/backend/quote-terms" };
    format!("{base}?sk={key}#terms")
}

fn clean_points(f: &TermsForm) -> Vec<String> {
    f.point.iter().map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|p| !p.is_empty()).collect()
}

fn valid_points(points: &[String]) -> bool {
    !points.is_empty() && points.len() <= 40 && points.iter().all(|p| p.chars().count() <= 1500)
}

#[derive(Deserialize)]
pub struct TermsForm {
    #[serde(default)]
    point: Vec<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    reset: Option<String>,
    #[serde(default)]
    back: String,
}

/// Saves a template: a built-in key (CLOUD, NETWORK, TRANSIT, KSO, MANAGED) or an extra template's id.
pub async fn save(State(state): State<AppState>, Staff(user): Staff, Path(key): Path<String>, Form(f): Form<TermsForm>) -> AppResult<Response> {
    guard(&user)?;
    let back = back_to(&f.back, &key);
    if BUILTIN.iter().any(|b| b.0 == key) {
        if f.reset.is_some() {
            sqlx::query("DELETE FROM quote_terms WHERE key = $1").bind(&key).execute(&state.db).await?;
            audit(&state.db, Some(user.id), Some(&user.email), "settings.quote_terms_reset", "settings", None, Some(serde_json::json!({ "key": key }))).await?;
            return Ok(redirect_ok(&back, "Quotation terms restored to default."));
        }
        let points = clean_points(&f);
        if !valid_points(&points) {
            return Err(AppError::flash(&back, "Write 1 to 40 points, each at most 1,500 characters."));
        }
        sqlx::query("INSERT INTO quote_terms (key, points, updated_by) VALUES ($1, $2, $3) ON CONFLICT (key) DO UPDATE SET points = $2, updated_by = $3, updated_at = now()")
            .bind(&key)
            .bind(&points)
            .bind(user.id)
            .execute(&state.db)
            .await?;
        audit(&state.db, Some(user.id), Some(&user.email), "settings.quote_terms", "settings", None, Some(serde_json::json!({ "key": key, "points": points.len() }))).await?;
        return Ok(redirect_ok(&back, "Quotation terms saved. They apply to quotations not yet accepted."));
    }
    let id = Uuid::parse_str(&key).map_err(|_| AppError::NotFound)?;
    let points = clean_points(&f);
    let name = f.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if !len_between(&name, 2, 60) {
        return Err(AppError::flash(&back, "Enter a template name of 2 to 60 characters."));
    }
    if !valid_points(&points) {
        return Err(AppError::flash(&back, "Write 1 to 40 points, each at most 1,500 characters."));
    }
    let res = sqlx::query("UPDATE quote_term_templates SET name = $2, points = $3, updated_by = $4, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(&name)
        .bind(&points)
        .bind(user.id)
        .execute(&state.db)
        .await;
    match res {
        Ok(r) if r.rows_affected() == 0 => return Err(AppError::NotFound),
        Ok(_) => {}
        Err(e) => {
            let e: AppError = e.into();
            return Err(if e.is_unique_violation() { AppError::flash(&back, "A template with that name already exists in this service line.") } else { e });
        }
    }
    audit(&state.db, Some(user.id), Some(&user.email), "settings.quote_template", "quote_template", Some(id), Some(serde_json::json!({ "name": name, "points": points.len() }))).await?;
    Ok(redirect_ok(&back, "Quotation terms saved. They apply to quotations not yet accepted."))
}

#[derive(Deserialize)]
pub struct NewTemplateForm {
    line: String,
    name: String,
    #[serde(default)]
    back: String,
}

/// Adds an extra template to a line, starting from the line's general terms.
pub async fn create(State(state): State<AppState>, Staff(user): Staff, Form(f): Form<NewTemplateForm>) -> AppResult<Response> {
    guard(&user)?;
    let back = back_to(&f.back, "");
    let name = f.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if !matches!(f.line.as_str(), "CLOUD" | "NETWORK" | "MANAGED") || !len_between(&name, 2, 60) {
        return Err(AppError::flash(&back, "Enter a template name of 2 to 60 characters."));
    }
    let base = super::billing_pdf::sk_points_for(&state.db, None, &f.line, false).await?;
    let res = sqlx::query_scalar::<_, Uuid>("INSERT INTO quote_term_templates (service_line, name, points, updated_by) VALUES ($1::service_line, $2, $3, $4) RETURNING id")
        .bind(&f.line)
        .bind(&name)
        .bind(&base)
        .bind(user.id)
        .fetch_one(&state.db)
        .await;
    let id = match res {
        Ok(id) => id,
        Err(e) => {
            let e: AppError = e.into();
            return Err(if e.is_unique_violation() { AppError::flash(&back, "A template with that name already exists in this service line.") } else { e });
        }
    };
    audit(&state.db, Some(user.id), Some(&user.email), "settings.quote_template_created", "quote_template", Some(id), Some(serde_json::json!({ "line": f.line, "name": name }))).await?;
    Ok(redirect_ok(&back_to(&f.back, &id.to_string()), "Template added. Edit its points, then save."))
}

#[derive(Deserialize)]
pub struct BackForm {
    #[serde(default)]
    back: String,
}

/// Removes an extra template; categories bound to it fall back to the line's built-in template.
pub async fn delete(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<BackForm>) -> AppResult<Response> {
    guard(&user)?;
    let used: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM product_categories WHERE sk_template_id = $1)").bind(id).fetch_one(&state.db).await?;
    if used {
        return Err(AppError::flash(&back_to(&f.back, &id.to_string()), "This template is still used by a product category. Move those categories to another template first."));
    }
    let name: Option<String> = sqlx::query_scalar("DELETE FROM quote_term_templates WHERE id = $1 RETURNING name").bind(id).fetch_optional(&state.db).await?;
    let name = name.ok_or(AppError::NotFound)?;
    audit(&state.db, Some(user.id), Some(&user.email), "settings.quote_template_deleted", "quote_template", Some(id), Some(serde_json::json!({ "name": name }))).await?;
    Ok(redirect_ok(&back_to(&f.back, ""), "Template removed."))
}

#[derive(Deserialize)]
pub struct PreviewForm {
    #[serde(default)]
    point: Vec<String>,
    #[serde(default)]
    line: String,
}

/// A sample quotation PDF with the points as they are in the editor (saved or not).
pub async fn preview(State(state): State<AppState>, Staff(user): Staff, Form(f): Form<PreviewForm>) -> AppResult<Response> {
    guard(&user)?;
    let points: Vec<String> = f.point.iter().map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|p| !p.is_empty()).take(40).collect();
    let line = if matches!(f.line.as_str(), "CLOUD" | "NETWORK" | "MANAGED") { f.line.clone() } else { "CLOUD".into() };
    let bytes = super::billing_pdf::preview_quotation(&state, &line, points).await?;
    Ok(super::billing_pdf::pdf_response(bytes, "pratinjau-penawaran"))
}

/// Templates a category of this line can be bound to: (value, label).
pub async fn choices(db: &sqlx::PgPool) -> AppResult<Vec<(String, String, String)>> {
    let extra: Vec<(Uuid, String, String)> = sqlx::query_as("SELECT id, service_line::text, name FROM quote_term_templates ORDER BY lower(name)").fetch_all(db).await?;
    Ok(extra.into_iter().map(|(id, line, name)| (line, id.to_string(), name)).collect())
}
