//! Stage 4e — collections and after-sales: payment promises, "needs suspend" tasks for NOC (three unpaid months
//! without a promise), early-termination penalties and the Wise Managed follow-up reminders for sales.

use crate::auth::{CurrentUser, Staff};
use crate::calc::{self, Line};
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::state::AppState;
use crate::util::audit;
use axum::extract::{Path, State};
use axum::response::Response;
use axum::Form;
use chrono::{Datelike, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Unpaid months that make a customer a suspend candidate.
pub const SUSPEND_AFTER_MONTHS: i64 = 3;

fn today(state: &AppState) -> NaiveDate {
    (Utc::now() + chrono::Duration::hours(state.cfg.tz_offset_hours as i64)).date_naive()
}

// ───────────── Payment promises ─────────────

#[derive(Deserialize)]
pub struct PromiseForm {
    promise_date: String,
    #[serde(default)]
    note: String,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Promise {
    pub id: Uuid,
    pub promise_date: NaiveDate,
    pub note: Option<String>,
    pub created_at: chrono::DateTime<Utc>,
    pub created_by_name: Option<String>,
}

pub async fn promises_for(state: &AppState, customer_id: Uuid) -> AppResult<Vec<Promise>> {
    Ok(sqlx::query_as(
        "SELECT p.id, p.promise_date, p.note, p.created_at, NULLIF(u.full_name, '') AS created_by_name FROM payment_promises p
         LEFT JOIN users u ON u.id = p.created_by WHERE p.customer_id = $1 ORDER BY p.promise_date DESC LIMIT 20",
    )
    .bind(customer_id)
    .fetch_all(&state.db)
    .await?)
}

/// Finance records the customer's promise to pay; it postpones the suspend task until that date.
pub async fn add_promise(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<PromiseForm>) -> AppResult<Response> {
    let back = format!("/backend/customers/{id}#promises");
    if !(user.caps.finance || user.caps.customers) {
        return Err(AppError::flash(back, "Payment promises are recorded by finance."));
    }
    let date = NaiveDate::parse_from_str(f.promise_date.trim(), "%Y-%m-%d").map_err(|_| AppError::flash(&back, "Choose the promised payment date."))?;
    let t = today(&state);
    if date < t || date > t + chrono::Duration::days(90) {
        return Err(AppError::flash(back, "The promised date must be within the next 90 days."));
    }
    let note: String = f.note.trim().chars().take(500).collect();
    let pid: Uuid = sqlx::query_scalar("INSERT INTO payment_promises (customer_id, promise_date, note, created_by) VALUES ($1, $2, NULLIF($3, ''), $4) RETURNING id")
        .bind(id)
        .bind(date)
        .bind(&note)
        .bind(user.id)
        .fetch_one(&state.db)
        .await?;
    // An open suspend task waits until the promise date.
    sqlx::query("UPDATE noc_tasks SET status = 'DISMISSED', closed_by = $2, closed_at = now(), detail = COALESCE(detail, '') || ' · janji bayar ' || $3 WHERE customer_id = $1 AND kind = 'SUSPEND' AND status = 'OPEN'")
        .bind(id)
        .bind(user.id)
        .bind(date.format("%d/%m/%Y").to_string())
        .execute(&state.db)
        .await?;
    audit(&state.db, Some(user.id), Some(&user.email), "customer.payment_promise", "customer", Some(id), Some(serde_json::json!({ "promise": pid, "date": date, "note": note }))).await?;
    Ok(redirect_ok(&back, "Payment promise recorded."))
}

// ───────────── Suspend tasks ─────────────

#[derive(Serialize, sqlx::FromRow)]
pub struct Task {
    pub id: Uuid,
    pub customer_id: Uuid,
    pub customer_code: String,
    pub customer_name: String,
    pub detail: Option<String>,
    pub created_at: chrono::DateTime<Utc>,
    pub active_services: i64,
}

pub async fn open_tasks(state: &AppState) -> AppResult<Vec<Task>> {
    Ok(sqlx::query_as(
        "SELECT t.id, t.customer_id, c.customer_code, COALESCE(c.company_name, c.full_name, c.customer_code) AS customer_name, t.detail, t.created_at,
                (SELECT count(*) FROM user_services s WHERE s.customer_id = t.customer_id AND s.status = 'ACTIVE') AS active_services
         FROM noc_tasks t JOIN customers c ON c.id = t.customer_id WHERE t.status = 'OPEN' ORDER BY t.created_at",
    )
    .fetch_all(&state.db)
    .await?)
}

/// Customers with unpaid, overdue invoices spanning three or more months and no promise still running get a
/// "needs suspend" task (once). NOC switches the services off by hand and confirms here.
pub async fn run_suspend_tasks(state: &AppState) -> AppResult<u32> {
    let t = today(state);
    let rows: Vec<(Uuid, i64, i64)> = sqlx::query_as(
        "SELECT d.customer_id, count(DISTINCT date_trunc('month', d.issue_date)) AS months, sum(d.total)::bigint AS owed
         FROM billing_documents d JOIN customers c ON c.id = d.customer_id
         WHERE d.doc_type = 'INV' AND d.status IN ('APPROVED', 'SENT') AND d.due_date < $1 AND c.archived_at IS NULL
           AND EXISTS (SELECT 1 FROM user_services s WHERE s.customer_id = d.customer_id AND s.status = 'ACTIVE')
           AND NOT EXISTS (SELECT 1 FROM payment_promises p WHERE p.customer_id = d.customer_id AND p.promise_date >= $1)
         GROUP BY d.customer_id
         HAVING count(DISTINCT date_trunc('month', d.issue_date)) >= $2 OR min(d.issue_date) <= ($1::date - make_interval(months => $2::int))",
    )
    .bind(t)
    .bind(SUSPEND_AFTER_MONTHS)
    .fetch_all(&state.db)
    .await?;
    let mut created = 0;
    for (customer_id, months, owed) in rows {
        let detail = format!("{months} bulan belum dibayar · {}", crate::render::format_idr(owed));
        let id: Option<Uuid> = sqlx::query_scalar("INSERT INTO noc_tasks (kind, customer_id, detail) VALUES ('SUSPEND', $1, $2) ON CONFLICT DO NOTHING RETURNING id")
            .bind(customer_id)
            .bind(&detail)
            .fetch_optional(&state.db)
            .await?;
        if let Some(id) = id {
            created += 1;
            audit(&state.db, None, Some("system"), "noc.suspend_task", "noc_task", Some(id), Some(serde_json::json!({ "customer": customer_id, "months": months, "owed": owed }))).await?;
            sqlx::query(
                "INSERT INTO notifications (user_id, title, body, link)
                 SELECT DISTINCT user_id, 'Service needs suspending', $1, '/backend/services' FROM user_roles
                 WHERE role IN ('direktur', 'cto', 'manager') AND account_enabled(user_id)",
            )
            .bind(&detail)
            .execute(&state.db)
            .await?;
        }
    }
    Ok(created)
}

#[derive(Deserialize)]
pub struct TaskForm {
    action: String,
}

/// NOC confirms the services were switched off (they are marked suspended) or dismisses the task.
pub async fn close_task(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<TaskForm>) -> AppResult<Response> {
    let back = "/backend/services";
    if !user.caps.noc {
        return Err(AppError::flash(back, "Only NOC can close suspend tasks."));
    }
    let mut tx = state.db.begin().await?;
    let customer: Option<Uuid> = sqlx::query_scalar("SELECT customer_id FROM noc_tasks WHERE id = $1 AND status = 'OPEN' FOR UPDATE").bind(id).fetch_optional(&mut *tx).await?;
    let Some(customer) = customer else { return Err(AppError::flash(back, "This task is already closed.")) };
    let (status, msg) = match f.action.as_str() {
        "done" => {
            sqlx::query("UPDATE user_services SET status = 'SUSPENDED', suspended_at = now() WHERE customer_id = $1 AND status = 'ACTIVE'").bind(customer).execute(&mut *tx).await?;
            ("DONE", "Services marked as suspended.")
        }
        "dismiss" => ("DISMISSED", "Task dismissed."),
        _ => return Err(AppError::BadRequest("action".into())),
    };
    sqlx::query("UPDATE noc_tasks SET status = $2, closed_by = $3, closed_at = now() WHERE id = $1").bind(id).bind(status).bind(user.id).execute(&mut *tx).await?;
    audit(&mut *tx, Some(user.id), Some(&user.email), &format!("noc.task_{}", f.action), "noc_task", Some(id), Some(serde_json::json!({ "customer": customer }))).await?;
    tx.commit().await?;
    Ok(redirect_ok(back, msg))
}

// ───────────── Early-termination penalty ─────────────

/// Whole months still left on the contract (a started month counts).
pub fn remaining_months(today: NaiveDate, end: NaiveDate) -> i64 {
    if end <= today {
        return 0;
    }
    let mut m = (end.year() - today.year()) as i64 * 12 + end.month() as i64 - today.month() as i64;
    if end.day() > today.day() {
        m += 1;
    }
    m.max(1)
}

/// Denda putus kontrak: Wise Cloud membayar penuh sisa masa kontrak (S&K); lini lain 50%.
pub fn penalty_amount(monthly: i64, months: i64, line: &str) -> i64 {
    if line == "CLOUD" {
        monthly * months
    } else {
        (monthly * months + 1) / 2
    }
}

/// (customer, name, unit price, cycle, contract end, service line, customer type) of a terminated service.
type ServiceTerms = (Uuid, String, i64, String, Option<NaiveDate>, String, String);

/// Called when a service is terminated: drafts the penalty invoice (awaiting approval) when the contract runs on.
pub async fn penalty_on_termination(state: &AppState, service_id: Uuid, actor: &CurrentUser) -> AppResult<Option<String>> {
    let row: Option<ServiceTerms> = sqlx::query_as(
        "SELECT s.customer_id, s.service_name, s.unit_price, s.billing_cycle::text, s.contract_end, s.service_line::text, c.customer_type::text
         FROM user_services s JOIN customers c ON c.id = s.customer_id WHERE s.id = $1",
    )
    .bind(service_id)
    .fetch_optional(&state.db)
    .await?;
    let Some((customer_id, name, price, cycle, Some(end), line, ctype)) = row else { return Ok(None) };
    let months = remaining_months(today(state), end);
    let monthly = price / calc::cycle_months(&cycle);
    if months == 0 || monthly <= 0 {
        return Ok(None);
    }
    let amount = penalty_amount(monthly, months, &line);
    let share = if line == "CLOUD" { "" } else { "50% × " };
    let lines = vec![Line { description: format!("Denda putus kontrak — {name} ({share}{} × {months} bulan)", crate::render::format_idr(monthly)), quantity: Decimal::ONE, unit_price: amount }];
    let exempt = if super::billing_pdf::is_kso_quote(&state.db, Some(&line), &[&name]).await? { amount } else { 0 };
    let t = calc::compute_totals_exempt(&lines, exempt, ctype == "ENT");
    let company = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
    let issue = today(state);
    let due = issue + chrono::Duration::days(company.due_days(Some(&line)));
    let mut tx = state.db.begin().await?;
    let (doc_id, number): (Uuid, String) = sqlx::query_as(
        "INSERT INTO billing_documents (doc_type, customer_id, issue_date, due_date, notes, created_by, subtotal, dpp, vat, stamp_duty, total, service_line)
         VALUES ('INV', $1, $2, $3, $4, $5, $6, $7, $8, 0, $9, $10::service_line) RETURNING id, doc_number",
    )
    .bind(customer_id)
    .bind(issue)
    .bind(due)
    .bind(format!("Early termination: contract ends {}.", end.format("%d/%m/%Y")))
    .bind(actor.id)
    .bind(t.subtotal)
    .bind(t.dpp)
    .bind(t.vat)
    .bind(t.total)
    .bind(&line)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO billing_items (document_id, description, quantity, unit_price, amount, sort_order, line_kind, service_id) VALUES ($1, $2, 1, $3, $3, 0, 'OTHER', $4)")
        .bind(doc_id)
        .bind(&lines[0].description)
        .bind(amount)
        .bind(service_id)
        .execute(&mut *tx)
        .await?;
    audit(&mut *tx, Some(actor.id), Some(&actor.email), "billing.penalty", "billing_document", Some(doc_id), Some(serde_json::json!({ "doc_number": number, "service": service_id, "months": months, "amount": amount })))
        .await?;
    sqlx::query(
        "INSERT INTO notifications (user_id, title, body, link)
         SELECT DISTINCT user_id, 'Penalty invoice awaiting approval', $1, '/backend/billing/' || $2::text FROM user_roles
         WHERE role IN ('direktur', 'cto', 'admin') AND account_enabled(user_id)",
    )
    .bind(&number)
    .bind(doc_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(number))
}

// ───────────── Sales follow-ups ─────────────

#[derive(Serialize, sqlx::FromRow)]
pub struct Followup {
    pub id: Uuid,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub due_date: NaiveDate,
    pub note: Option<String>,
}

pub async fn open_followups(state: &AppState) -> AppResult<Vec<Followup>> {
    Ok(sqlx::query_as(
        "SELECT f.id, f.customer_id, COALESCE(c.company_name, c.full_name, c.customer_code) AS customer_name, f.due_date, f.note
         FROM sales_followups f JOIN customers c ON c.id = f.customer_id WHERE f.done_at IS NULL ORDER BY f.due_date LIMIT 100",
    )
    .fetch_all(&state.db)
    .await?)
}

/// Reminds sales once a follow-up falls due.
pub async fn run_followups(state: &AppState) -> AppResult<u32> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "UPDATE sales_followups f SET notified_at = now() FROM customers c
         WHERE c.id = f.customer_id AND f.done_at IS NULL AND f.notified_at IS NULL AND f.due_date <= $1
         RETURNING f.id, COALESCE(c.company_name, c.full_name, c.customer_code)",
    )
    .bind(today(state))
    .fetch_all(&state.db)
    .await?;
    for (_, name) in &rows {
        sqlx::query(
            "INSERT INTO notifications (user_id, title, body, link)
             SELECT DISTINCT user_id, 'Follow up for a new project', $1, '/backend/sales' FROM user_roles
             WHERE role IN ('direktur', 'cto', 'manager') AND account_enabled(user_id)",
        )
        .bind(name)
        .execute(&state.db)
        .await?;
    }
    Ok(rows.len() as u32)
}

pub async fn followup_done(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let res = sqlx::query("UPDATE sales_followups SET done_at = now(), done_by = $2 WHERE id = $1 AND done_at IS NULL").bind(id).bind(user.id).execute(&state.db).await?;
    if res.rows_affected() == 1 {
        audit(&state.db, Some(user.id), Some(&user.email), "sales.followup_done", "sales_followup", Some(id), None).await?;
    }
    Ok(redirect_ok("/backend/sales", "Follow-up marked as done."))
}

/// Stage-4 housekeeping, run with the hourly lifecycle.
pub async fn run_all(state: &AppState) -> AppResult<u32> {
    Ok(super::docs::apply_pending_changes(state, None).await? + run_suspend_tasks(state).await? + run_followups(state).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn penalty_math() {
        let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
        assert_eq!(remaining_months(d(2026, 12, 16), d(2027, 6, 16)), 6);
        assert_eq!(remaining_months(d(2026, 12, 16), d(2027, 6, 20)), 7);
        assert_eq!(remaining_months(d(2026, 12, 16), d(2026, 12, 10)), 0);
        assert_eq!(remaining_months(d(2026, 12, 16), d(2026, 12, 20)), 1);
        assert_eq!(penalty_amount(2_000_000, 6, "NETWORK"), 6_000_000);
        assert_eq!(penalty_amount(2_000_000, 6, "CLOUD"), 12_000_000);
    }
}
