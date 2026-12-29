//! Cek coverage / survey Wise Network, diisi sales sebelum penawaran (calon pelanggan atau lokasi baru pelanggan).
use axum::extract::{Form, State};
use axum::response::Response;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::flash::redirect_ok;
use crate::util::audit;
use crate::auth::Staff;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

#[derive(Serialize, sqlx::FromRow)]
pub struct Check {
    pub id: Uuid,
    pub address: String,
    pub coords: String,
    pub service: String,
    pub capacity: String,
    pub result: String,
    pub extra_fee: i64,
    pub pop: String,
    pub media: String,
    pub lead_days: Option<i32>,
    pub note: String,
    pub created_at: DateTime<Utc>,
    pub checked_by: Option<String>,
}

pub async fn list(db: &sqlx::PgPool, prospect_id: Option<Uuid>, customer_id: Option<Uuid>) -> AppResult<Vec<Check>> {
    // Pelanggan yang dulu calon pelanggan tetap membawa hasil cek lamanya.
    Ok(sqlx::query_as(
        "SELECT k.id, k.address, k.coords, k.service, k.capacity, k.result, k.extra_fee, k.pop, k.media, k.lead_days, k.note, k.created_at,
                COALESCE(u.full_name, u.email::text) AS checked_by
         FROM coverage_checks k LEFT JOIN users u ON u.id = k.created_by
         WHERE k.prospect_id = $1 OR k.customer_id = $2 OR k.prospect_id IN (SELECT id FROM prospects WHERE customer_id = $2)
         ORDER BY k.created_at DESC LIMIT 50",
    )
    .bind(prospect_id)
    .bind(customer_id)
    .fetch_all(db)
    .await?)
}

#[derive(Deserialize)]
pub struct CheckForm {
    prospect_id: Option<Uuid>,
    customer_id: Option<Uuid>,
    #[serde(default)]
    address: String,
    #[serde(default)]
    coords: String,
    #[serde(default)]
    service: String,
    #[serde(default)]
    capacity: String,
    #[serde(default)]
    result: String,
    #[serde(default)]
    extra_fee: String,
    #[serde(default)]
    pop: String,
    #[serde(default)]
    point_b: String,
    #[serde(default)]
    interconnect: String,
    #[serde(default)]
    media: String,
    #[serde(default)]
    lead_days: String,
    #[serde(default)]
    note: String,
}

pub async fn create(State(state): State<AppState>, Staff(user): Staff, Form(f): Form<CheckForm>) -> AppResult<Response> {
    let back = match (f.prospect_id, f.customer_id) {
        (Some(p), None) => format!("/backend/sales/prospects/{p}"),
        (None, Some(c)) => format!("/backend/customers/{c}"),
        _ => return Err(AppError::BadRequest("coverage".into())),
    };
    if !user.caps.sales {
        return Err(AppError::flash(back, "Coverage checks are filled in by the sales team."));
    }
    if super::am::Scope::load(&state.db, &user).await?.is_some_and(|s| !s.either(f.customer_id, f.prospect_id)) {
        return Err(AppError::NotFound);
    }
    let clip = |v: &str, n: usize| v.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(n).collect::<String>();
    // Bandwidth & transit diserahkan di titik interkoneksi; backhaul menjadikan titik interkoneksi sebagai titik A.
    let at_point = matches!(f.service.as_str(), "BANDWIDTH" | "TRANSIT");
    let backhaul = f.service == "BACKHAUL";
    if (at_point || backhaul) && !crate::settings::interconnect_list(&crate::settings::CompanySettings::load(&state.db, &state.cfg).await?.interconnect_points).contains(&f.interconnect) {
        return Err(AppError::flash(back, "Choose an interconnection point."));
    }
    let point_b = clip(&f.point_b, 160);
    if at_point && f.result != "NOT_COVERED" && point_b.is_empty() {
        return Err(AppError::flash(back, "Fill in point B (customer device)."));
    }
    let address = if at_point { format!("Titik interkoneksi {}", f.interconnect) } else { clip(&f.address, 400) };
    crate::util::check_field("Installation address", "address", &address).map_err(|m| AppError::flash(&back, m))?;
    let coords = match super::docs::parse_coords(&f.coords) {
        Some((lat, lng)) => format!("{lat:.6}, {lng:.6}"),
        None if f.coords.trim().is_empty() => String::new(),
        None => return Err(AppError::flash(back, "Coordinates must look like -6.208815, 106.829437 (latitude, longitude).")),
    };
    if !matches!(f.service.as_str(), "GENERAL" | "BACKHAUL" | "BANDWIDTH" | "TRANSIT" | "PARTNERSHIP") || !matches!(f.result.as_str(), "COVERED" | "COVERED_EXTRA" | "NOT_COVERED") {
        return Err(AppError::flash(back, "Choose the service and the result."));
    }
    let extra_fee: i64 = if f.result == "COVERED_EXTRA" { f.extra_fee.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0) } else { 0 };
    if f.result == "COVERED_EXTRA" && !(1..=10_000_000_000).contains(&extra_fee) {
        return Err(AppError::flash(back, "Fill in the additional fee."));
    }
    let note = clip(&f.note, 1000);
    if f.result == "NOT_COVERED" && note.is_empty() {
        return Err(AppError::flash(back, "Fill in the reason why the location is not covered."));
    }
    let lead_days: Option<i32> = f.lead_days.trim().parse().ok().filter(|d| (1..=365).contains(d));
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO coverage_checks (prospect_id, customer_id, address, coords, service, capacity, result, extra_fee, pop, media, lead_days, note, created_by, point_b)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) RETURNING id",
    )
    .bind(f.prospect_id)
    .bind(f.customer_id)
    .bind(&address)
    .bind(&coords)
    .bind(&f.service)
    .bind(clip(&f.capacity, 80))
    .bind(&f.result)
    .bind(extra_fee)
    .bind(if backhaul { f.interconnect.clone() } else if at_point { String::new() } else { clip(&f.pop, 120) })
    .bind(clip(&f.media, 80))
    .bind(lead_days)
    .bind(&note)
    .bind(user.id)
    .bind(if at_point { point_b } else { String::new() })
    .fetch_one(&state.db)
    .await?;
    audit(&state.db, Some(user.id), Some(&user.email), "coverage.checked", "coverage_check", Some(id), Some(serde_json::json!({ "result": f.result, "extra_fee": extra_fee }))).await?;
    Ok(redirect_ok(&back, "Coverage check saved."))
}
