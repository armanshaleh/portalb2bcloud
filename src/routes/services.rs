//! Service management & inventory (/backend/services): create, activate, suspend, terminate,
//! edit price/cycle and rack/U/IP/VLAN. Customers see their services on the dashboard.

use super::staff::{customer_options, local_today};
use crate::auth::Staff;
use crate::calc;
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::render::page;
use crate::state::AppState;
use crate::util::{audit, len_between, parse_money};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Form;
use chrono::{DateTime, Utc};
use minijinja::context;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize, sqlx::FromRow)]
pub struct ServiceRow {
    pub id: Uuid,
    pub service_code: String,
    pub service_name: String,
    pub status: String,
    pub billing_cycle: String,
    pub unit_price: i64,
    pub setup_fee: i64,
    pub rack: Option<String>,
    pub u_position: Option<String>,
    pub ip_addresses: Option<String>,
    pub vlan: Option<String>,
    pub notes: Option<String>,
    pub activated_at: Option<DateTime<Utc>>,
    pub suspended_at: Option<DateTime<Utc>>,
    pub terminated_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub next_invoice_date: Option<chrono::NaiveDate>,
    pub setup_billed: bool,
    pub product_id: Option<Uuid>,
    pub product_code: Option<String>,
    pub customer_id: Uuid,
    pub customer_code: String,
    pub customer_name: String,
    pub customer_status: String,
    pub service_line: String,
}

pub const SERVICE_SELECT: &str = "SELECT s.id, s.service_code, s.service_name, s.status::text AS status, s.billing_cycle::text AS billing_cycle,
        s.unit_price, s.setup_fee, s.rack, s.u_position, s.ip_addresses, s.vlan, s.notes, s.activated_at, s.suspended_at, s.terminated_at, s.created_at,
        s.next_invoice_date, s.setup_billed, s.product_id, p.code AS product_code,
        c.id AS customer_id, c.customer_code, COALESCE(c.company_name, c.full_name, c.customer_code) AS customer_name, c.status::text AS customer_status,
        s.service_line::text AS service_line
     FROM user_services s JOIN customers c ON c.id = s.customer_id LEFT JOIN products p ON p.id = s.product_id";

#[derive(Deserialize)]
pub struct ListQuery {
    status: Option<String>,
    q: Option<String>,
    customer: Option<Uuid>,
}

#[derive(Serialize, sqlx::FromRow)]
struct ProductOpt {
    id: Uuid,
    code: String,
    name: String,
    unit_price: i64,
    setup_fee: i64,
}

pub async fn list(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<ListQuery>) -> AppResult<Response> {
    let rows: Vec<ServiceRow> = sqlx::query_as(&format!("{SERVICE_SELECT} WHERE c.archived_at IS NULL OR s.status <> 'TERMINATED' ORDER BY s.created_at DESC LIMIT 2000"))
        .fetch_all(&state.db)
        .await?;
    let filter = q.status.unwrap_or_else(|| "ALL".into());
    let search = q.q.unwrap_or_default().trim().to_lowercase();
    let filters: Vec<(&str, usize)> = ["ALL", "PENDING_ACTIVATION", "ACTIVE", "SUSPENDED", "TERMINATED"]
        .iter()
        .map(|f| (*f, if *f == "ALL" { rows.len() } else { rows.iter().filter(|s| s.status == *f).count() }))
        .collect();
    let shown: Vec<&ServiceRow> = rows
        .iter()
        .filter(|s| filter == "ALL" || s.status == filter)
        .filter(|s| q.customer.map(|c| s.customer_id == c).unwrap_or(true))
        .filter(|s| {
            search.is_empty()
                || format!(
                    "{} {} {} {} {} {} {}",
                    s.service_code,
                    s.service_name,
                    s.customer_code,
                    s.customer_name,
                    s.rack.clone().unwrap_or_default(),
                    s.ip_addresses.clone().unwrap_or_default(),
                    s.vlan.clone().unwrap_or_default()
                )
                .to_lowercase()
                .contains(&search)
        })
        .collect();
    let customers = customer_options(&state.db, true).await?;
    let products: Vec<ProductOpt> =
        sqlx::query_as("SELECT id, code, name, unit_price, setup_fee FROM products WHERE is_active AND charge_type = 'MONTHLY' ORDER BY code").fetch_all(&state.db).await?;
    page(
        &state,
        &headers,
        Some(&user),
        "staff/services.html",
        context! {
            title => "Active Services", subtitle => "All customer services",
            shown, filters, filter, search, customers, products, preselect => q.customer, tasks => super::collections::open_tasks(&state).await?,
        },
    )
    .await
}

#[derive(Deserialize)]
pub struct ServiceForm {
    customer_id: Option<Uuid>,
    product_id: Option<String>,
    service_name: String,
    billing_cycle: String,
    unit_price: String,
    setup_fee: String,
    rack: Option<String>,
    u_position: Option<String>,
    ip_addresses: Option<String>,
    vlan: Option<String>,
    notes: Option<String>,
    activate: Option<String>,
    next_invoice_date: Option<String>,
    setup_billed: Option<String>,
    service_line: Option<String>,
}

/// Service line from the form, else the product's, else Wise Cloud.
fn pick_line(form: &Option<String>, product_line: Option<String>, back: &str) -> AppResult<String> {
    match form.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(l @ ("CLOUD" | "NETWORK" | "MANAGED")) => Ok(l.to_string()),
        Some(_) => Err(AppError::flash(back, "Choose Wise Cloud, Wise Network or Wise Managed.")),
        None => Ok(product_line.unwrap_or_else(|| "CLOUD".into())),
    }
}

fn opt_text(v: &Option<String>, max: usize) -> Option<String> {
    v.as_ref().map(|s| s.trim().chars().take(max).collect::<String>()).filter(|s| !s.is_empty())
}

fn parse_product(v: &Option<String>, back: &str) -> AppResult<Option<Uuid>> {
    match v.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => Ok(Some(Uuid::parse_str(s).map_err(|_| AppError::flash(back, "Invalid product."))?)),
        None => Ok(None),
    }
}

/// Price left empty → the customer's private price, else the catalogue price.
async fn default_price(state: &AppState, customer: Uuid, product: Option<Uuid>) -> AppResult<(i64, i64, Option<String>, Option<String>)> {
    let Some(pid) = product else { return Ok((0, 0, None, None)) };
    let row: Option<(i64, i64, String, String)> = sqlx::query_as(
        "SELECT COALESCE(cp.unit_price, p.unit_price), COALESCE(cp.setup_fee, p.setup_fee), p.name, p.service_line::text
         FROM products p LEFT JOIN customer_prices cp ON cp.product_id = p.id AND cp.customer_id = $2 WHERE p.id = $1",
    )
    .bind(pid)
    .bind(customer)
    .fetch_optional(&state.db)
    .await?;
    Ok(row.map(|(u, s, n, l)| (u, s, Some(n), Some(l))).unwrap_or((0, 0, None, None)))
}

fn validate_cycle(c: &str, back: &str) -> AppResult<()> {
    if matches!(c, "MONTHLY" | "QUARTERLY" | "ANNUALLY") {
        Ok(())
    } else {
        Err(AppError::flash(back, "Choose a billing cycle."))
    }
}

pub async fn create(State(state): State<AppState>, Staff(user): Staff, Form(f): Form<ServiceForm>) -> AppResult<Response> {
    let back = "/backend/services";
    let customer_id = f.customer_id.ok_or_else(|| AppError::flash(back, "Choose a customer."))?;
    let (cstatus, archived): (String, bool) = sqlx::query_as("SELECT status::text, archived_at IS NOT NULL FROM customers WHERE id = $1")
        .bind(customer_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::flash(back, "Customer not found."))?;
    if archived || cstatus != "VERIFIED" {
        return Err(AppError::flash(back, "Services can only be added for verified, active customers."));
    }
    validate_cycle(&f.billing_cycle, back)?;
    let product = parse_product(&f.product_id, back)?;
    let (def_price, def_setup, product_name, product_line) = default_price(&state, customer_id, product).await?;
    let line = pick_line(&f.service_line, product_line, back)?;
    let name = if f.service_name.trim().is_empty() { product_name.unwrap_or_default() } else { f.service_name.trim().to_string() };
    if !len_between(&name, 2, 160) {
        return Err(AppError::flash(back, "Enter a service name (or choose a product)."));
    }
    let price = if f.unit_price.trim().is_empty() { def_price } else { parse_money(&f.unit_price).ok_or_else(|| AppError::flash(back, "Invalid price."))? };
    let setup = if f.setup_fee.trim().is_empty() { def_setup } else { parse_money(&f.setup_fee).ok_or_else(|| AppError::flash(back, "Invalid setup fee."))? };
    let activate = f.activate.is_some();
    let mut tx = state.db.begin().await?;
    let (id, code): (Uuid, String) = sqlx::query_as(
        "INSERT INTO user_services (service_code, customer_id, product_id, service_name, status, billing_cycle, unit_price, setup_fee,
                                    rack, u_position, ip_addresses, vlan, notes, activated_at, next_invoice_date, service_line)
         VALUES ('AUTO', $1, $2, $3, $4::service_status, $5::billing_cycle, $6, $7, $8, $9, $10, $11, $12, CASE WHEN $13 THEN now() END, CASE WHEN $13 THEN $14::date END, $15::service_line)
         RETURNING id, service_code",
    )
    .bind(customer_id)
    .bind(product)
    .bind(&name)
    .bind(if activate { "ACTIVE" } else { "PENDING_ACTIVATION" })
    .bind(&f.billing_cycle)
    .bind(price)
    .bind(setup)
    .bind(opt_text(&f.rack, 60))
    .bind(opt_text(&f.u_position, 60))
    .bind(opt_text(&f.ip_addresses, 500))
    .bind(opt_text(&f.vlan, 60))
    .bind(opt_text(&f.notes, 2000))
    .bind(activate)
    .bind(local_today(&state))
    .bind(&line)
    .fetch_one(&mut *tx)
    .await?;
    audit(&mut *tx, Some(user.id), Some(&user.email), "service.created", "service", Some(id), Some(serde_json::json!({ "code": code, "price": price, "active": activate }))).await?;
    tx.commit().await?;
    Ok(redirect_ok(&format!("/backend/services/{id}"), &format!("Service {code} created.")))
}

async fn load(state: &AppState, id: Uuid) -> AppResult<ServiceRow> {
    sqlx::query_as(&format!("{SERVICE_SELECT} WHERE s.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)
}

pub async fn detail(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let s = load(&state, id).await?;
    let products: Vec<ProductOpt> = sqlx::query_as("SELECT id, code, name, unit_price, setup_fee FROM products ORDER BY code").fetch_all(&state.db).await?;
    // First-month pro-rata if the service were activated today (monthly services).
    let prorata = (s.status == "PENDING_ACTIVATION" && s.billing_cycle == "MONTHLY").then(|| calc::pro_rata(s.unit_price, local_today(&state)));
    let title = format!("{} · {}", s.service_code, s.service_name);
    let pending: Option<(String, i64, chrono::NaiveDate)> =
        sqlx::query_as("SELECT pending_name, pending_price, pending_from FROM user_services WHERE id = $1 AND pending_from IS NOT NULL").bind(id).fetch_optional(&state.db).await?;
    let pending = pending.map(|(name, price, from)| context! { name, price, from });
    let changes: Vec<(Uuid, String, String, String, String)> = sqlx::query_as(
        "SELECT id, COALESCE(doc_number, ''), status, data->>'new_name', data->>'effective_date' FROM service_docs
         WHERE doc_kind = 'BA' AND data->>'change' = '1' AND data->>'service_id' = $1::text ORDER BY created_at DESC",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    let changes: Vec<_> = changes.into_iter().map(|(id, number, status, new_name, effective)| context! { id, number, status, new_name, effective }).collect();
    type TicketLine = (Uuid, Option<String>, String, String, DateTime<Utc>);
    let tickets: Vec<TicketLine> =
        sqlx::query_as("SELECT id, ticket_no, subject, status::text, created_at FROM tickets WHERE service_id = $1 ORDER BY created_at DESC LIMIT 50").bind(id).fetch_all(&state.db).await?;
    let tickets: Vec<_> = tickets.into_iter().map(|(id, no, subject, status, created_at)| context! { id, no, subject, status, created_at }).collect();
    let q: Option<Uuid> = sqlx::query_scalar("SELECT quotation_id FROM user_services WHERE id = $1").bind(id).fetch_one(&state.db).await?;
    let trial = match q {
        Some(q) => super::docs::trials(&state, None, Some(q)).await?.into_iter().next(),
        None => None,
    };
    let open_ticket: Option<(Uuid, String)> = if trial.as_ref().map(|t| t.held).unwrap_or(false) {
        sqlx::query_as("SELECT id, ticket_no FROM tickets WHERE customer_id = (SELECT customer_id FROM user_services WHERE id = $1) AND status IN ('OPEN', 'IN_PROGRESS') ORDER BY created_at LIMIT 1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?
    } else {
        None
    };
    page(&state, &headers, Some(&user), "staff/service.html", context! { title, subtitle => format!("{} · {}", s.customer_code, s.customer_name), s, products, prorata, pending, changes, tickets, trial, open_ticket }).await
}

pub async fn update(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<ServiceForm>) -> AppResult<Response> {
    let back = format!("/backend/services/{id}");
    let current = load(&state, id).await?;
    if current.status == "TERMINATED" {
        return Err(AppError::flash(back, "Terminated services are read-only."));
    }
    validate_cycle(&f.billing_cycle, &back)?;
    let product = parse_product(&f.product_id, &back)?;
    let line = pick_line(&f.service_line, Some(current.service_line.clone()), &back)?;
    if !len_between(&f.service_name, 2, 160) {
        return Err(AppError::flash(back, "Enter a service name."));
    }
    let price = parse_money(&f.unit_price).ok_or_else(|| AppError::flash(&back, "Invalid price."))?;
    let setup = if f.setup_fee.trim().is_empty() { 0 } else { parse_money(&f.setup_fee).ok_or_else(|| AppError::flash(&back, "Invalid setup fee."))? };
    let next = match f.next_invoice_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => Some(crate::util::parse_date(d).ok_or_else(|| AppError::flash(&back, "Invalid next invoice date."))?),
        None => None,
    };
    sqlx::query(
        "UPDATE user_services SET product_id = $2, service_name = $3, billing_cycle = $4::billing_cycle, unit_price = $5, setup_fee = $6,
                rack = $7, u_position = $8, ip_addresses = $9, vlan = $10, notes = $11,
                next_invoice_date = CASE WHEN $14 THEN $12 ELSE next_invoice_date END,
                setup_billed = CASE WHEN $14 THEN $13 ELSE setup_billed END, service_line = $15::service_line WHERE id = $1",
    )
    .bind(id)
    .bind(product)
    .bind(f.service_name.trim())
    .bind(&f.billing_cycle)
    .bind(price)
    .bind(setup)
    .bind(opt_text(&f.rack, 60))
    .bind(opt_text(&f.u_position, 60))
    .bind(opt_text(&f.ip_addresses, 500))
    .bind(opt_text(&f.vlan, 60))
    .bind(opt_text(&f.notes, 2000))
    .bind(next)
    .bind(f.setup_billed.is_some())
    // Billing fields only change when the form sent them (older clients/API calls leave them alone).
    .bind(f.next_invoice_date.is_some())
    .bind(&line)
    .execute(&state.db)
    .await?;
    audit(
        &state.db,
        Some(user.id),
        Some(&user.email),
        "service.updated",
        "service",
        Some(id),
        Some(serde_json::json!({ "old_price": current.unit_price, "new_price": price, "old_cycle": current.billing_cycle, "new_cycle": f.billing_cycle })),
    )
    .await?;
    Ok(redirect_ok(&back, "Service updated."))
}

#[derive(Deserialize)]
pub struct StatusForm {
    action: String,
    #[serde(default)]
    confirm: Option<String>,
}

pub async fn set_status(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<StatusForm>) -> AppResult<Response> {
    let back = format!("/backend/services/{id}");
    let mut tx = state.db.begin().await?;
    let row: Option<(String, String, bool)> = sqlx::query_as(
        "SELECT s.status::text, c.status::text, c.archived_at IS NOT NULL FROM user_services s JOIN customers c ON c.id = s.customer_id WHERE s.id = $1 FOR UPDATE OF s",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (status, cstatus, archived) = row.ok_or(AppError::NotFound)?;
    let today = local_today(&state);
    let msg = match (f.action.as_str(), status.as_str()) {
        ("activate", "PENDING_ACTIVATION" | "SUSPENDED") => {
            if archived || cstatus != "VERIFIED" {
                // Lifecycle suspensions come from overdue invoices; the customer must be re-activated first.
                return Err(AppError::flash(back, "Re-activate the customer account first (check overdue invoices)."));
            }
            // Billing (re)starts today: no back-billing for the time the service was suspended.
            sqlx::query(
                "UPDATE user_services SET status = 'ACTIVE', activated_at = COALESCE(activated_at, now()), suspended_at = NULL,
                        next_invoice_date = GREATEST(COALESCE(next_invoice_date, $2), $2) WHERE id = $1",
            )
            .bind(id)
            .bind(today)
            .execute(&mut *tx)
            .await?;
            if status == "SUSPENDED" { "Service re-activated." } else { "Service activated." }
        }
        ("suspend", "ACTIVE") => {
            sqlx::query("UPDATE user_services SET status = 'SUSPENDED', suspended_at = now() WHERE id = $1").bind(id).execute(&mut *tx).await?;
            "Service suspended."
        }
        ("terminate", "PENDING_ACTIVATION" | "ACTIVE" | "SUSPENDED") => {
            let code: String = sqlx::query_scalar("SELECT service_code FROM user_services WHERE id = $1").bind(id).fetch_one(&mut *tx).await?;
            if f.confirm.as_deref().map(str::trim) != Some(code.as_str()) {
                return Err(AppError::flash(back, format!("Type {code} to confirm termination.")));
            }
            sqlx::query("UPDATE user_services SET status = 'TERMINATED', terminated_at = now() WHERE id = $1").bind(id).execute(&mut *tx).await?;
            "Service terminated."
        }
        _ => return Err(AppError::flash(back, "That action does not apply to the service's current status.")),
    };
    audit(&mut *tx, Some(user.id), Some(&user.email), &format!("service.{}", f.action), "service", Some(id), Some(serde_json::json!({ "from": status }))).await?;
    tx.commit().await?;
    if f.action == "activate" && status == "PENDING_ACTIVATION" {
        super::docs::on_service_activated(&state, id, (user.id, &user.email)).await?;
    }
    if f.action == "terminate" {
        if let Some(number) = super::collections::penalty_on_termination(&state, id, &user).await? {
            return Ok(redirect_ok(&back, &format!("{msg} {} {number}.", crate::i18n::tr_in(&user.language, "Penalty invoice drafted:"))));
        }
    }
    if f.action == "suspend" {
        return Ok(crate::flash::redirect_ok_undo(&back, msg, &format!("/backend/services/{id}/status?action=activate")));
    }
    Ok(redirect_ok(&back, msg))
}
