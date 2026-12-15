//! Runtime configuration, read once from the environment (or `.env`).

use anyhow::{bail, Context, Result};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub from: String,
    /// `starttls` (port 587), `tls` (port 465) or `none` (local relay).
    pub security: String,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub bind: String,
    /// Public base URL, e.g. `https://portal.wisecloud.id` (no trailing slash).
    pub app_url: String,
    pub storage_dir: PathBuf,
    /// Random secret (≥ 32 chars) used to sign captcha tokens.
    pub app_secret: String,
    pub cookie_secure: bool,
    pub cron_secret: Option<String>,
    pub cron_secret_previous: Option<String>,
    pub kuma_webhook_secret: Option<String>,
    pub smtp: Option<SmtpConfig>,
    /// Hours offset used to display timestamps (7 = WIB).
    pub tz_offset_hours: i32,
    /// Run the billing lifecycle, recurring invoices and email delivery inside the app.
    pub internal_scheduler: bool,
    /// Trust X-Forwarded-For / X-Real-IP from a reverse proxy (only when BIND is not public).
    pub trust_proxy: bool,
    /// Development/test only: skip captcha checks.
    pub captcha_disabled: bool,
    /// Staff must enable 2FA before using backend pages.
    pub require_staff_2fa: bool,
    /// Recurring invoices are generated this many days before the period starts.
    pub recurring_lead_days: i64,
    /// Due date = period start + this many days.
    pub invoice_due_days: i64,
    /// Printed on PDF invoices.
    pub company_address: String,
    pub company_npwp: String,
    pub payment_info: String,
}

fn opt(key: &str) -> Option<String> {
    std::env::var(key).ok().map(|v| unquote(v.trim()).to_string()).filter(|v| !v.is_empty())
}

/// Panels such as Easypanel/Docker pass `KEY="value"` literally, quotes included; .env files strip them.
/// Accept both by removing one pair of matching outer quotes.
fn unquote(v: &str) -> &str {
    for q in ['"', '\''] {
        if v.len() >= 2 && v.starts_with(q) && v.ends_with(q) {
            return &v[1..v.len() - 1];
        }
    }
    v
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let database_url = opt("DATABASE_URL").context("DATABASE_URL is required")?;
        let app_secret = opt("APP_SECRET").context("APP_SECRET is required (openssl rand -hex 32)")?;
        if app_secret.len() < 32 {
            bail!("APP_SECRET must be at least 32 characters");
        }
        let app_url = opt("APP_URL")
            .unwrap_or_else(|| "http://localhost:3000".into())
            .trim_end_matches('/')
            .to_string();
        let smtp = match opt("SMTP_HOST") {
            Some(host) => Some(SmtpConfig {
                host,
                port: opt("SMTP_PORT").and_then(|p| p.parse().ok()).unwrap_or(587),
                username: opt("SMTP_USERNAME").unwrap_or_default(),
                password: opt("SMTP_PASSWORD").unwrap_or_default(),
                from: {
                    let from = opt("SMTP_FROM").context("SMTP_FROM is required when SMTP_HOST is set")?;
                    crate::mail::parse_mailbox(&from).map_err(|e| {
                        anyhow::anyhow!("SMTP_FROM: {e}; use e.g. Wise Cloud <noreply@example.com>")
                    })?;
                    from
                },
                security: opt("SMTP_SECURITY").unwrap_or_else(|| "starttls".into()),
            }),
            None => None,
        };
        Ok(Self {
            database_url,
            bind: opt("BIND").unwrap_or_else(|| "127.0.0.1:3000".into()),
            cookie_secure: opt("COOKIE_SECURE")
                .map(|v| v == "true" || v == "1")
                .unwrap_or_else(|| app_url.starts_with("https://")),
            app_url,
            storage_dir: PathBuf::from(opt("STORAGE_DIR").unwrap_or_else(|| "./storage".into())),
            app_secret,
            cron_secret: opt("CRON_SECRET"),
            cron_secret_previous: opt("CRON_SECRET_PREVIOUS"),
            kuma_webhook_secret: opt("UPTIME_KUMA_WEBHOOK_SECRET"),
            smtp,
            tz_offset_hours: opt("TZ_OFFSET_HOURS").and_then(|v| v.parse().ok()).unwrap_or(7),
            internal_scheduler: opt("INTERNAL_SCHEDULER").map(|v| v != "false" && v != "0").unwrap_or(true),
            trust_proxy: opt("TRUST_PROXY").map(|v| v == "true" || v == "1").unwrap_or(true),
            captcha_disabled: opt("CAPTCHA_DISABLED").map(|v| v == "true" || v == "1").unwrap_or(false),
            require_staff_2fa: opt("REQUIRE_STAFF_2FA").map(|v| v == "true" || v == "1").unwrap_or(false),
            recurring_lead_days: opt("RECURRING_LEAD_DAYS").and_then(|v| v.parse().ok()).filter(|v: &i64| (0..=31).contains(v)).unwrap_or(7),
            invoice_due_days: opt("INVOICE_DUE_DAYS").and_then(|v| v.parse().ok()).filter(|v: &i64| (0..=90).contains(v)).unwrap_or(14),
            company_address: opt("COMPANY_ADDRESS").unwrap_or_default(),
            company_npwp: opt("COMPANY_NPWP").unwrap_or_default(),
            payment_info: opt("PAYMENT_INFO").unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::unquote;

    #[test]
    fn strips_one_pair_of_outer_quotes() {
        assert_eq!(unquote("\"Wise Cloud <a@b.id>\""), "Wise Cloud <a@b.id>");
        assert_eq!(unquote("'x'"), "x");
        assert_eq!(unquote("Artawise@2023"), "Artawise@2023");
        assert_eq!(unquote("\""), "\"");
        assert!("Wise Cloud <a@b.id>".parse::<lettre::message::Mailbox>().is_ok());
        assert!("\"Wise Cloud <a@b.id>\"".parse::<lettre::message::Mailbox>().is_err());
    }
}
