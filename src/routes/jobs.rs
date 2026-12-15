//! Background jobs: email delivery of notifications (outbox) and recurring invoices from active services.

use super::staff::local_today;
use crate::calc::{self, Line};
use crate::error::AppResult;
use crate::i18n;
use crate::state::AppState;
use crate::util::audit;
use chrono::{Datelike, Duration, NaiveDate};
use rust_decimal::Decimal;
use uuid::Uuid;

// ───────────── Email outbox ─────────────

#[derive(sqlx::FromRow)]
struct Pending {
    id: Uuid,
    title: String,
    body: Option<String>,
    link: Option<String>,
    email: String,
    language: String,
    wants: bool,
    enabled: bool,
    customer_id: Option<Uuid>,
}

/// Emails new notifications (each at most once). Customers' billing notices also go to the Billing PIC,
/// ticket/network notices to the Technical PIC. Returns the number of notifications emailed.
pub async fn send_pending_emails(state: &AppState) -> AppResult<u32> {
    let Some(smtp) = state.cfg.smtp.as_ref() else { return Ok(0) };
    let rows: Vec<Pending> = sqlx::query_as(
        "SELECT n.id, n.title, n.body, n.link, u.email, u.language, u.email_notifications AS wants, account_enabled(u.id) AS enabled,
                (SELECT c.id FROM customers c WHERE c.user_id = u.id) AS customer_id
         FROM notifications n JOIN users u ON u.id = n.user_id
         WHERE n.emailed_at IS NULL AND n.email_attempts < 5 AND n.created_at > now() - interval '2 days'
         ORDER BY n.created_at LIMIT 50",
    )
    .fetch_all(&state.db)
    .await?;
    let mut sent = 0;
    for n in rows {
        if !n.wants || !n.enabled {
            sqlx::query("UPDATE notifications SET emailed_at = now() WHERE id = $1").bind(n.id).execute(&state.db).await?;
            continue;
        }
        let mut to = vec![n.email.clone()];
        if let (Some(cid), Some(link)) = (n.customer_id, n.link.as_deref()) {
            let pic = if link.starts_with("/user/billing") {
                Some("BILLING")
            } else if link.starts_with("/user/tickets") || link.starts_with("/user/network") {
                Some("TECHNICAL")
            } else {
                None
            };
            if let Some(kind) = pic {
                let extra: Option<String> = sqlx::query_scalar("SELECT lower(email) FROM customer_contacts WHERE customer_id = $1 AND contact_type = $2::contact_type")
                    .bind(cid)
                    .bind(kind)
                    .fetch_optional(&state.db)
                    .await?;
                if let Some(e) = extra.filter(|e| !to.contains(e) && crate::security::valid_email(e)) {
                    to.push(e);
                }
            }
        }
        let lang = n.language.as_str();
        let title = i18n::tr_in(lang, &n.title);
        let url = format!("{}{}", state.cfg.app_url, n.link.as_deref().filter(|l| l.starts_with('/')).unwrap_or("/"));
        let body = format!(
            "{}\n\n{}\n{}\n\n{}: {url}\n\n— Wise Cloud · PT Arta Teletama Teknologi\n{}",
            i18n::tr_in(lang, "Hello,"),
            title,
            n.body.as_deref().unwrap_or(""),
            i18n::tr_in(lang, "Open in the portal"),
            i18n::tr_in(lang, "You receive this because email notifications are on in your account settings."),
        );
        let subject = format!("[Wise Cloud] {title}");
        let mut ok = true;
        for rcpt in &to {
            if let Err(e) = crate::mail::send(Some(smtp), rcpt, &subject, body.clone()).await {
                tracing::warn!(error = %e, to = %rcpt, "notification email failed");
                ok = false;
            }
        }
        if ok {
            sqlx::query("UPDATE notifications SET emailed_at = now() WHERE id = $1").bind(n.id).execute(&state.db).await?;
            sent += 1;
        } else {
            sqlx::query("UPDATE notifications SET email_attempts = email_attempts + 1 WHERE id = $1").bind(n.id).execute(&state.db).await?;
        }
    }
    Ok(sent)
}

// ───────────── Recurring invoices ─────────────

fn first_of_next_month(d: NaiveDate) -> NaiveDate {
    let (y, m) = if d.month() == 12 { (d.year() + 1, 1) } else { (d.year(), d.month() + 1) };
    NaiveDate::from_ymd_opt(y, m, 1).unwrap()
}

pub fn add_months(d: NaiveDate, months: i64) -> NaiveDate {
    let total = d.year() as i64 * 12 + d.month0() as i64 + months;
    let (y, m) = ((total.div_euclid(12)) as i32, (total.rem_euclid(12) + 1) as u32);
    let last = first_of_next_month(NaiveDate::from_ymd_opt(y, m, 1).unwrap()).pred_opt().unwrap().day();
    NaiveDate::from_ymd_opt(y, m, d.day().min(last)).unwrap()
}

fn month_label(d: NaiveDate) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {}", M[d.month0() as usize], d.year())
}

/// One billing period for a service starting at `start`: (description, unit price, next start).
/// Monthly services that start mid-month get a pro-rata line up to the end of that month first.
pub fn period_line(name: &str, price: i64, cycle: &str, start: NaiveDate) -> (String, i64, NaiveDate) {
    let months = calc::cycle_months(cycle);
    if cycle == "MONTHLY" && start.day() != 1 {
        let next = first_of_next_month(start);
        let last = next.pred_opt().unwrap();
        return (
            format!("{name} — {} to {} {} (pro-rata)", start.format("%d"), last.format("%d"), month_label(start)),
            calc::pro_rata(price, start),
            next,
        );
    }
    let next = add_months(start, months);
    let label = if months == 1 { month_label(start) } else { format!("{} – {}", month_label(start), month_label(next.pred_opt().unwrap())) };
    (format!("{name} — {label}"), price * months, next)
}

#[derive(sqlx::FromRow)]
struct DueService {
    id: Uuid,
    service_name: String,
    billing_cycle: String,
    unit_price: i64,
    setup_fee: i64,
    setup_billed: bool,
    next_invoice_date: NaiveDate,
}

/// Creates one invoice per customer covering every active service whose next period starts within the
/// lead window. Invoices start PENDING_APPROVAL (superuser approval, like every other document).
pub async fn run_recurring(state: &AppState) -> AppResult<u32> {
    let today = local_today(state);
    let horizon = today + Duration::days(state.cfg.recurring_lead_days);
    let customers: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT DISTINCT c.id, c.customer_type::text FROM user_services s JOIN customers c ON c.id = s.customer_id
         WHERE s.status = 'ACTIVE' AND s.next_invoice_date <= $1 AND c.status = 'VERIFIED' AND c.archived_at IS NULL",
    )
    .bind(horizon)
    .fetch_all(&state.db)
    .await?;
    let mut created = 0;
    for (customer_id, ctype) in customers {
        let mut tx = state.db.begin().await?;
        let services: Vec<DueService> = sqlx::query_as(
            "SELECT id, service_name, billing_cycle::text AS billing_cycle, unit_price, setup_fee, setup_billed, next_invoice_date
             FROM user_services WHERE customer_id = $1 AND status = 'ACTIVE' AND next_invoice_date <= $2
             ORDER BY created_at FOR UPDATE SKIP LOCKED",
        )
        .bind(customer_id)
        .bind(horizon)
        .fetch_all(&mut *tx)
        .await?;
        if services.is_empty() {
            continue;
        }
        let mut lines: Vec<(Line, Uuid)> = Vec::new();
        let mut earliest = services[0].next_invoice_date;
        for s in &services {
            earliest = earliest.min(s.next_invoice_date);
            let (desc, amount, next) = period_line(&s.service_name, s.unit_price, &s.billing_cycle, s.next_invoice_date);
            lines.push((Line { description: desc, quantity: Decimal::ONE, unit_price: amount }, s.id));
            if !s.setup_billed && s.setup_fee > 0 {
                lines.push((Line { description: format!("{} — one-time setup fee", s.service_name), quantity: Decimal::ONE, unit_price: s.setup_fee }, s.id));
            }
            sqlx::query("UPDATE user_services SET next_invoice_date = $2, setup_billed = true WHERE id = $1").bind(s.id).bind(next).execute(&mut *tx).await?;
        }
        let plain: Vec<Line> = lines.iter().map(|(l, _)| l.clone()).collect();
        let t = calc::compute_totals(&plain, ctype == "ENT");
        let due = earliest.max(today) + Duration::days(state.cfg.invoice_due_days);
        let (doc_id, number): (Uuid, String) = sqlx::query_as(
            "INSERT INTO billing_documents (doc_type, customer_id, issue_date, due_date, notes, subtotal, dpp, vat, stamp_duty, total, is_recurring)
             VALUES ('INV', $1, $2, $3, $4, $5, $6, $7, $8, $9, true) RETURNING id, doc_number",
        )
        .bind(customer_id)
        .bind(today)
        .bind(due)
        .bind(format!("Recurring invoice for services starting {}.", earliest.format("%d %b %Y")))
        .bind(t.subtotal)
        .bind(t.dpp)
        .bind(t.vat)
        .bind(t.stamp_duty)
        .bind(t.total)
        .fetch_one(&mut *tx)
        .await?;
        for (i, (l, sid)) in lines.iter().enumerate() {
            sqlx::query("INSERT INTO billing_items (document_id, description, quantity, unit_price, amount, sort_order, service_id) VALUES ($1,$2,$3,$4,$5,$6,$7)")
                .bind(doc_id)
                .bind(&l.description)
                .bind(l.quantity)
                .bind(l.unit_price)
                .bind(l.amount())
                .bind(i as i32)
                .bind(sid)
                .execute(&mut *tx)
                .await?;
        }
        // Superusers approve it like any other document.
        sqlx::query(
            "INSERT INTO notifications (user_id, title, body, link)
             SELECT DISTINCT r.user_id, 'Recurring invoice awaiting approval', $1, '/backend/billing/' || $2::text
             FROM user_roles r WHERE r.role = 'superuser' AND account_enabled(r.user_id)",
        )
        .bind(&number)
        .bind(doc_id)
        .execute(&mut *tx)
        .await?;
        audit(&mut *tx, None, Some("system"), "billing.recurring", "billing_document", Some(doc_id), Some(serde_json::json!({ "doc_number": number, "lines": lines.len(), "total": t.total }))).await?;
        tx.commit().await?;
        created += 1;
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    #[test]
    fn monthly_mid_month_is_pro_rata_then_full() {
        let (desc, amt, next) = period_line("Colo", 3_000_000, "MONTHLY", d("2026-11-16"));
        assert_eq!(amt, 1_500_000);
        assert_eq!(next, d("2026-12-01"));
        assert!(desc.contains("pro-rata"));
        let (desc, amt, next) = period_line("Colo", 3_000_000, "MONTHLY", next);
        assert_eq!((amt, next), (3_000_000, d("2027-01-01")));
        assert_eq!(desc, "Colo — Dec 2026");
    }
    #[test]
    fn quarterly_and_annual_periods() {
        let (desc, amt, next) = period_line("IP", 100, "QUARTERLY", d("2026-12-01"));
        assert_eq!((amt, next), (300, d("2027-03-01")));
        assert_eq!(desc, "IP — Dec 2026 – Feb 2027");
        let (_, amt, next) = period_line("IP", 100, "ANNUALLY", d("2026-01-31"));
        assert_eq!((amt, next), (1200, d("2027-01-31")));
        assert_eq!(add_months(d("2026-01-31"), 1), d("2026-02-28"));
    }
}
