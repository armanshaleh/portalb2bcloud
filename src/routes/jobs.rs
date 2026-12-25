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
    wants: bool,
    enabled: bool,
    customer_id: Option<Uuid>,
}

/// Emails new notifications (each at most once). Customers' billing notices also go to the Billing PIC,
/// ticket/network notices to the Technical PIC. Returns the number of notifications emailed.
pub async fn send_pending_emails(state: &AppState) -> AppResult<u32> {
    if !crate::settings::noreply_configured(state) {
        return Ok(0);
    }
    let rows: Vec<Pending> = sqlx::query_as(
        "SELECT n.id, n.title, n.body, n.link, u.email, u.email_notifications AS wants, account_enabled(u.id) AS enabled,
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
        // Setiap email berisi Indonesia lalu Inggris, apa pun bahasa akun penerimanya.
        let mut mailbox = None;
        let mut parts = Vec::new();
        for lang in ["id", "en"] {
            let title = i18n::tr_in(lang, &n.title);
            let url = format!("{}{}", state.cfg.app_url, n.link.as_deref().filter(|l| l.starts_with('/')).unwrap_or("/"));
            // Kanvas e-due / e-ticket / e-bast: judul, ringkasan bila ada dokumen tagihan, tombol ke portal, catatan.
            let mut facts = String::new();
            let mut badge = String::new();
            let mut note = i18n::tr_in(lang, "You receive this because email notifications are on in your account settings.");
            if let Some(bid) = n.link.as_deref().and_then(|l| l.strip_prefix("/user/billing/")).and_then(|v| Uuid::parse_str(v).ok()) {
                let doc: Option<(Option<String>, i64, Option<chrono::NaiveDate>, Option<String>)> =
                    sqlx::query_as("SELECT doc_number, total, due_date, service_line::text FROM billing_documents WHERE id = $1").bind(bid).fetch_optional(&state.db).await?;
                if let Some((number, total, due, line)) = doc {
                    facts = format!(
                        "| {}: {}\n| Total: {}\n| {}: {}\n\n",
                        i18n::tr_in(lang, "Number"),
                        number.unwrap_or_default(),
                        crate::render::format_idr(total),
                        i18n::tr_in(lang, "Due date"),
                        due.map(if lang == "id" { crate::mail::date_id } else { crate::mail::date_en }).unwrap_or_else(|| "-".into())
                    );
                    let l = crate::mail::line_badge(line.as_deref());
                    if !l.is_empty() {
                        badge = format!("@@ {l}\n\n");
                    }
                    note = i18n::tr_in(lang, "If you have already paid, ignore this email. Payments are recorded once the funds reach us.");
                    mailbox = Some(crate::settings::Mailbox::Billing);
                }
            }
            let text = n.body.as_deref().map(|b| i18n::tr_in(lang, &crate::mail::one_line(b))).unwrap_or_default();
            parts.push(format!(
                "{badge}# {}\n\n{}\n\n{}{facts}[[{}]] {url}\n\n~ {note}",
                crate::mail::one_line(&title),
                i18n::tr_in(lang, "Hello,"),
                if text.is_empty() { String::new() } else { format!("{text}\n\n") },
                i18n::tr_in(lang, match n.link.as_deref().unwrap_or("") {
                    l if l.starts_with("/user/billing") => "View Invoice",
                    l if l.starts_with("/user/tickets") => "View Ticket",
                    l if l.starts_with("/user/docs") || l.starts_with("/backend/docs") => "View Document",
                    _ => "Open in the portal",
                }),
            ));
        }
        let body = crate::mail::bilingual(&parts[0], &parts[1]);
        let (id_title, en_title) = (i18n::tr_in("id", &n.title), i18n::tr_in("en", &n.title));
        let subject = crate::mail::bilingual(&format!("[Wise Zone] {id_title}"), &format!("[Wise Zone] {en_title}"));
        let mut ok = true;
        for rcpt in &to {
            let out = crate::mail::Outgoing { mailbox, to: rcpt, subject: &subject, body: body.clone(), reply_to: None, attachment: None, actor: None, priority: 9 };
            if let Err(e) = crate::mail::deliver(state, out).await {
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

// ───────────── Email queue ─────────────

#[derive(sqlx::FromRow)]
struct QueuedEmail {
    id: Uuid,
    mailbox: Option<String>,
    to_addr: String,
    subject: String,
    body: String,
    reply_to: Option<String>,
    attachment_name: Option<String>,
    attachment_mime: Option<String>,
    attachment: Option<Vec<u8>>,
    actor_id: Option<Uuid>,
    actor_email: Option<String>,
    attempts: i32,
}

/// Maximum delivery attempts before an email is marked FAILED (retries wait 1, 2, 3, 4 minutes).
const EMAIL_MAX_ATTEMPTS: i32 = 5;

/// Sends due queued emails through each mailbox's own account (else no-reply), never faster than one email per
/// account every `interval_secs`. `last` remembers when each account last sent. Returns how many were sent.
pub async fn run_outbox(state: &AppState, last: &mut std::collections::HashMap<&'static str, std::time::Instant>) -> AppResult<u32> {
    use crate::settings::{CompanySettings, Mailbox, SmtpProfiles};
    let rows: Vec<QueuedEmail> = sqlx::query_as(
        "SELECT id, mailbox, to_addr, subject, body, reply_to, attachment_name, attachment_mime, attachment, actor_id, actor_email, attempts
         FROM email_outbox WHERE status = 'QUEUED' AND next_attempt_at <= now() ORDER BY priority, created_at LIMIT 100",
    )
    .fetch_all(&state.db)
    .await?;
    if rows.is_empty() {
        return Ok(0);
    }
    let profiles = SmtpProfiles::load(&state.db).await?;
    let company = CompanySettings::load(&state.db, &state.cfg).await?;
    let interval = std::time::Duration::from_secs(profiles.interval_secs.clamp(1, 60));
    let mut sent = 0;
    for r in rows {
        let own = r.mailbox.as_deref().and_then(Mailbox::parse).and_then(|m| profiles.own(m, &company, &state.cfg.app_secret).map(|c| (c, m.key())));
        let (smtp, via) = match own {
            Some((c, v)) => (Some(c), v),
            None => (state.cfg.smtp.clone(), "no-reply"),
        };
        if last.get(via).is_some_and(|t| t.elapsed() < interval) {
            continue;
        }
        last.insert(via, std::time::Instant::now());
        let attachment = match (&r.attachment_name, r.attachment, &r.attachment_mime) {
            (Some(n), Some(b), Some(m)) => Some((n.clone(), b, m.as_str())),
            _ => None,
        };
        let result = crate::mail::send_with(smtp.as_ref(), &r.to_addr, &r.subject, r.body, r.reply_to.as_deref(), attachment, &company).await;
        let error = match result {
            Ok(true) => None,
            Ok(false) => Some("SMTP not configured".to_string()),
            Err(e) => Some(e.to_string()),
        };
        let details = serde_json::json!({ "to": r.to_addr, "subject": r.subject, "via": via, "attachment": r.attachment_name, "error": error });
        let action = match &error {
            None => {
                sqlx::query("UPDATE email_outbox SET status = 'SENT', via = $2, sent_at = now(), body = '', attachment = NULL, last_error = NULL WHERE id = $1")
                    .bind(r.id)
                    .bind(via)
                    .execute(&state.db)
                    .await?;
                sent += 1;
                "email.sent"
            }
            Some(e) => {
                let attempts = r.attempts + 1;
                let failed = attempts >= EMAIL_MAX_ATTEMPTS;
                sqlx::query(
                    "UPDATE email_outbox SET attempts = $2, last_error = $3, via = $4, status = CASE WHEN $5 THEN 'FAILED' ELSE 'QUEUED' END,
                            next_attempt_at = now() + make_interval(mins => $2), attachment = CASE WHEN $5 THEN NULL ELSE attachment END, body = CASE WHEN $5 THEN '' ELSE body END
                     WHERE id = $1",
                )
                .bind(r.id)
                .bind(attempts)
                .bind(e)
                .bind(via)
                .bind(failed)
                .execute(&state.db)
                .await?;
                tracing::warn!(error = %e, to = %r.to_addr, attempts, "email delivery failed");
                if failed { "email.failed" } else { "email.retry" }
            }
        };
        crate::util::audit(&state.db, r.actor_id, r.actor_email.as_deref(), action, "email", Some(r.id), Some(details)).await?;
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

/// The first day of the month an invoice run targets: invoices are issued on the 1st (prepaid).
/// On the 1st itself that is today; otherwise the coming 1st.
pub fn invoice_month(today: NaiveDate) -> NaiveDate {
    if today.day() == 1 {
        today
    } else {
        first_of_next_month(today)
    }
}

/// One billing period for a service starting at `start`: (description, unit price, next start).
/// A service that starts mid-month first gets a pro-rata line up to the end of that month, so every
/// later period is aligned to the 1st.
pub fn period_line(name: &str, price: i64, cycle: &str, start: NaiveDate) -> (String, i64, NaiveDate) {
    let months = calc::cycle_months(cycle);
    if start.day() != 1 {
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

/// Every period of a service that starts before `until` (exclusive), e.g. activated 15 Nov and invoiced
/// on 1 Dec: the pro-rata 15–30 Nov line plus the whole of December.
pub fn periods_until(name: &str, price: i64, cycle: &str, mut start: NaiveDate, until: NaiveDate) -> (Vec<(String, i64)>, NaiveDate) {
    let mut out = Vec::new();
    while start < until && out.len() < 24 {
        let (desc, amount, next) = period_line(name, price, cycle, start);
        out.push((desc, amount));
        start = next;
    }
    (out, start)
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
    service_line: String,
}

/// Drafts the invoices due on the coming 1st (from `RECURRING_LEAD_DAYS` before it). One invoice per customer
/// per service line (Wise Cloud / Network / Managed), or a single merged invoice when the customer asked for it.
/// Each covers every uncovered period that starts before the end of that month. Invoices start
/// PENDING_APPROVAL (superuser approval, like every other document).
pub async fn run_recurring(state: &AppState) -> AppResult<u32> {
    let today = local_today(state);
    let month = invoice_month(today);
    if (month - today).num_days() > state.cfg.recurring_lead_days {
        return Ok(0);
    }
    // Service changes (BA ke-2) that start with the period about to be billed take effect first.
    super::docs::apply_changes_before_billing(state).await?;
    let until = first_of_next_month(month);
    let company = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
    let customers: Vec<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT DISTINCT c.id, c.customer_type::text, c.merge_invoices FROM user_services s JOIN customers c ON c.id = s.customer_id
         WHERE s.status = 'ACTIVE' AND s.next_invoice_date < $1 AND c.status = 'VERIFIED' AND c.archived_at IS NULL",
    )
    .bind(until)
    .fetch_all(&state.db)
    .await?;
    let mut created = 0;
    for (customer_id, ctype, merge) in customers {
        let mut tx = state.db.begin().await?;
        let services: Vec<DueService> = sqlx::query_as(
            "SELECT id, service_name, billing_cycle::text AS billing_cycle, unit_price, setup_fee, setup_billed, next_invoice_date,
                    service_line::text AS service_line
             FROM user_services WHERE customer_id = $1 AND status = 'ACTIVE' AND next_invoice_date < $2
             ORDER BY service_line, created_at FOR UPDATE SKIP LOCKED",
        )
        .bind(customer_id)
        .bind(until)
        .fetch_all(&mut *tx)
        .await?;
        // Internet Partnership (bulanan tanpa PPN) selalu faktur tagihannya sendiri, walau pelanggan minta faktur tagihan digabung.
        let mut groups: Vec<((bool, Option<String>), Vec<&DueService>)> = Vec::new();
        for s in &services {
            let partnership = super::billing_pdf::is_kso_quote(&state.db, Some(&s.service_line), &[&s.service_name]).await?;
            let key = (partnership, (partnership || !merge).then(|| s.service_line.clone()));
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, v)) => v.push(s),
                None => groups.push((key, vec![s])),
            }
        }
        for ((partnership, line_key), group) in groups {
            let mut lines: Vec<(Line, Uuid, &str)> = Vec::new();
            for s in &group {
                let (periods, next) = periods_until(&s.service_name, s.unit_price, &s.billing_cycle, s.next_invoice_date, until);
                for (desc, amount) in periods {
                    lines.push((Line { description: desc, quantity: Decimal::ONE, unit_price: amount }, s.id, "MRC"));
                }
                if !s.setup_billed && s.setup_fee > 0 {
                    lines.push((Line { description: format!("{} — one-time setup fee", s.service_name), quantity: Decimal::ONE, unit_price: s.setup_fee }, s.id, "OTC"));
                }
                sqlx::query("UPDATE user_services SET next_invoice_date = $2, setup_billed = true WHERE id = $1").bind(s.id).bind(next).execute(&mut *tx).await?;
            }
            if lines.is_empty() {
                continue;
            }
            let plain: Vec<Line> = lines.iter().map(|(l, _, _)| l.clone()).collect();
            let exempt = if partnership { lines.iter().filter(|(_, _, k)| *k == "MRC").map(|(l, _, _)| l.amount()).sum() } else { 0 };
            let t = calc::compute_totals_exempt(&plain, exempt, ctype == "ENT");
            let issue = month.max(today);
            let due = issue + Duration::days(company.due_days(line_key.as_deref()));
            let (doc_id, number): (Uuid, String) = sqlx::query_as(
                "INSERT INTO billing_documents (doc_type, customer_id, issue_date, due_date, notes, subtotal, dpp, vat, stamp_duty, total, is_recurring, service_line)
                 VALUES ('INV', $1, $2, $3, $4, $5, $6, $7, 0, $8, true, $9::service_line) RETURNING id, doc_number",
            )
            .bind(customer_id)
            .bind(issue)
            .bind(due)
            .bind(format!("Recurring invoice for {}.", month_label(month)))
            .bind(t.subtotal)
            .bind(t.dpp)
            .bind(t.vat)
            .bind(t.total)
            .bind(line_key.as_deref())
            .fetch_one(&mut *tx)
            .await?;
            for (i, (l, sid, kind)) in lines.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO billing_items (document_id, description, quantity, unit_price, amount, sort_order, service_id, line_kind)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8::line_kind)",
                )
                .bind(doc_id)
                .bind(&l.description)
                .bind(l.quantity)
                .bind(l.unit_price)
                .bind(l.amount())
                .bind(i as i32)
                .bind(sid)
                .bind(kind)
                .execute(&mut *tx)
                .await?;
            }
            sqlx::query(
                "INSERT INTO notifications (user_id, title, body, link)
                 SELECT DISTINCT r.user_id, 'Recurring invoice awaiting approval', $1, '/backend/billing/' || $2::text
                 FROM user_roles r WHERE r.role IN ('direktur', 'cto', 'admin') AND account_enabled(r.user_id)",
            )
            .bind(&number)
            .bind(doc_id)
            .execute(&mut *tx)
            .await?;
            audit(
                &mut *tx,
                None,
                Some("system"),
                "billing.recurring",
                "billing_document",
                Some(doc_id),
                Some(serde_json::json!({ "doc_number": number, "lines": lines.len(), "total": t.total, "service_line": line_key })),
            )
            .await?;
            created += 1;
        }
        tx.commit().await?;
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
    fn first_invoice_combines_pro_rata_and_current_month() {
        // Active from 15 Nov, invoiced on 1 Dec: 15–30 Nov pro-rata + December.
        let (p, next) = periods_until("Colo", 3_000_000, "MONTHLY", d("2026-11-15"), d("2027-01-01"));
        assert_eq!(p.len(), 2);
        assert!(p[0].0.contains("pro-rata"));
        assert_eq!(p[1], ("Colo — Dec 2026".to_string(), 3_000_000));
        assert_eq!(next, d("2027-01-01"));
        assert_eq!(invoice_month(d("2026-11-25")), d("2026-12-01"));
        assert_eq!(invoice_month(d("2026-12-01")), d("2026-12-01"));
        // Quarterly services are aligned to the 1st as well.
        let (p, next) = periods_until("IP", 100, "QUARTERLY", d("2026-11-16"), d("2027-01-01"));
        assert_eq!((p.len(), next), (2, d("2027-03-01")));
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
        let (_, amt, next) = period_line("IP", 100, "ANNUALLY", d("2026-01-01"));
        assert_eq!((amt, next), (1200, d("2027-01-01")));
        assert_eq!(add_months(d("2026-01-31"), 1), d("2026-02-28"));
    }
}
