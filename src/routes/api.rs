//! Machine endpoints: billing lifecycle cron and the Uptime Kuma webhook (Bearer secrets).

use crate::security::ct_eq;
use crate::state::AppState;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// POST /api/public/cron/billing-lifecycle — `Authorization: Bearer <CRON_SECRET>`.
pub async fn cron_lifecycle(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(current) = state.cfg.cron_secret.as_deref() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "CRON_SECRET not configured").into_response();
    };
    let Some(token) = bearer(&headers) else { return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response() };
    let ok = ct_eq(&token, current) || state.cfg.cron_secret_previous.as_deref().map(|p| ct_eq(&token, p)).unwrap_or(false);
    if !ok {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }
    match super::ops::run_lifecycle(&state).await {
        Ok(applied) => Json(json!({ "ok": true, "applied": applied })).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "lifecycle run failed");
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "ok": false }))).into_response()
        }
    }
}

#[derive(Deserialize)]
pub struct KumaHeartbeat {
    status: i64,
    ping: Option<f64>,
    msg: Option<String>,
    time: Option<String>,
    #[serde(rename = "monitorID")]
    monitor_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct KumaMonitor {
    id: i64,
}

#[derive(Deserialize)]
pub struct KumaPayload {
    heartbeat: Option<KumaHeartbeat>,
    monitor: Option<KumaMonitor>,
}

#[derive(Deserialize)]
pub struct TokenQuery {
    token: Option<String>,
}

/// Kuma sends "YYYY-MM-DD HH:mm:ss.SSS" in UTC.
fn parse_kuma_time(t: Option<&str>) -> DateTime<Utc> {
    let now = Utc::now();
    let Some(t) = t else { return now };
    let parsed = DateTime::parse_from_rfc3339(t)
        .map(|d| d.with_timezone(&Utc))
        .ok()
        .or_else(|| NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M:%S%.f").ok().map(|n| n.and_utc()));
    // Never accept timestamps from the future (would freeze the monitor's latest status).
    parsed.filter(|d| *d <= now + chrono::Duration::minutes(5)).unwrap_or(now)
}

/// POST /api/public/uptime/webhook — Bearer `UPTIME_KUMA_WEBHOOK_SECRET` (or `?token=`).
pub async fn uptime_webhook(State(state): State<AppState>, headers: HeaderMap, Query(q): Query<TokenQuery>, body: axum::body::Bytes) -> Response {
    let Some(secret) = crate::settings::kuma_token(&state).await else {
        return (StatusCode::SERVICE_UNAVAILABLE, "Webhook not configured").into_response();
    };
    let provided = bearer(&headers).or(q.token).unwrap_or_default();
    if !ct_eq(&provided, &secret) {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }
    let Ok(payload) = serde_json::from_slice::<KumaPayload>(&body) else {
        return (StatusCode::BAD_REQUEST, "Invalid payload").into_response();
    };
    let kuma_id = payload.monitor.as_ref().map(|m| m.id).or_else(|| payload.heartbeat.as_ref().and_then(|h| h.monitor_id));
    let (Some(hb), Some(kuma_id)) = (payload.heartbeat, kuma_id) else {
        // Kuma's "test notification" has no heartbeat — acknowledge it.
        return Json(json!({ "ok": true, "test": true })).into_response();
    };
    let status = match hb.status {
        0 => "DOWN",
        1 => "UP",
        2 => "PENDING",
        3 => "MAINTENANCE",
        _ => return (StatusCode::BAD_REQUEST, "Invalid status").into_response(),
    };
    let Ok(kuma_id) = i32::try_from(kuma_id) else { return (StatusCode::BAD_REQUEST, "Invalid monitor").into_response() };
    let monitor: Result<Option<Uuid>, _> = sqlx::query_scalar("SELECT id FROM network_monitors WHERE kuma_monitor_id = $1").bind(kuma_id).fetch_optional(&state.db).await;
    let monitor = match monitor {
        Ok(Some(m)) => m,
        Ok(None) => return Json(json!({ "ok": true, "ignored": "unlinked monitor" })).into_response(),
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "Monitor lookup failed").into_response(),
    };
    let checked_at = parse_kuma_time(hb.time.as_deref());
    let latency = hb.ping.filter(|p| p.is_finite() && *p >= 0.0);
    let message: Option<String> = hb.msg.map(|m| m.chars().take(500).collect());
    let result = async {
        let mut tx = state.db.begin().await?;
        sqlx::query("INSERT INTO monitor_heartbeats (monitor_id, status, latency_ms, message, checked_at) VALUES ($1, $2::monitor_status, $3, $4, $5)")
            .bind(monitor)
            .bind(status)
            .bind(latency)
            .bind(message)
            .bind(checked_at)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE network_monitors SET status = $2::monitor_status, last_latency_ms = $3, last_checked_at = $4
             WHERE id = $1 AND (last_checked_at IS NULL OR last_checked_at <= $4)",
        )
        .bind(monitor)
        .bind(status)
        .bind(latency)
        .bind(checked_at)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }
    .await;
    match result {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "heartbeat save failed");
            (StatusCode::INTERNAL_SERVER_ERROR, "Heartbeat save failed").into_response()
        }
    }
}
