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
    /// Days until an invoice is due, per service line (Wise Cloud / Network / Managed) and for merged invoices.
    pub due_days_cloud: i64,
    pub due_days_network: i64,
    pub due_days_managed: i64,
    pub due_days_merged: i64,
    /// Letterhead printed on PDF documents.
    pub company_phone: String,
    pub company_email: String,
    pub company_website: String,
    pub company_npwp: String,
    /// Offices for the letterhead footer: (label, address).
    pub company_offices: Vec<(String, String)>,
    /// Payment instructions on enterprise (berfaktur) invoices: company bank accounts.
    pub payment_info: String,
    /// Payment instructions on personal (non-faktur) invoices: the director's personal accounts.
    pub payment_info_personal: String,
}

impl Config {
    /// Due-date offset for an invoice of the given service line (`None` = merged / general).
    pub fn due_days(&self, line: Option<&str>) -> i64 {
        match line {
            Some("CLOUD") => self.due_days_cloud,
            Some("NETWORK") => self.due_days_network,
            Some("MANAGED") => self.due_days_managed,
            _ => self.due_days_merged,
        }
    }
}

const DEFAULT_OFFICES: &str = "VOffice|Jl. Gading Kirana Tim. No.A-11/15, RT.001/RW.8, Kel. Kelapa Gading Barat, Kec. Kelapa Gading, Jakarta Utara 14240;;\
Head Office|Jl. Patriot, RT.001/RW.003, Jakasampurna, Kec. Bekasi Barat, Kota Bekasi, Jawa Barat 17145;;\
NOC|Jl. Al-Ikhlas No.4, RT.010/RW.005, Jakasampurna, Kec. Bekasi Barat, Kota Bekasi, Jawa Barat 17145";

/// `Label|Address;;Label|Address` → pairs (empty parts skipped).
fn parse_offices(s: &str) -> Vec<(String, String)> {
    s.split(";;")
        .filter_map(|part| {
            let (label, address) = part.split_once('|')?;
            let (label, address) = (label.trim(), address.trim());
            (!label.is_empty() && !address.is_empty()).then(|| (label.to_string(), address.to_string()))
        })
        .collect()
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
        let days = |key: &str, default: i64| opt(key).and_then(|v| v.parse().ok()).filter(|v: &i64| (0..=90).contains(v)).unwrap_or(default);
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
                        anyhow::anyhow!("SMTP_FROM: {e}; use e.g. Wise Zone <noreply@example.com>")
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
            due_days_cloud: days("DUE_DAYS_CLOUD", 7),
            due_days_network: days("DUE_DAYS_NETWORK", 14),
            due_days_managed: days("DUE_DAYS_MANAGED", 21),
            due_days_merged: days("DUE_DAYS_MERGED", 7),
            company_phone: opt("COMPANY_PHONE").unwrap_or_else(|| "+62 21-89494376 / +62 812-7777-4860".into()),
            company_email: opt("COMPANY_EMAIL").unwrap_or_else(|| "info@wise.net.id".into()),
            company_website: opt("COMPANY_WEBSITE").unwrap_or_else(|| "wise.net.id".into()),
            company_npwp: opt("COMPANY_NPWP").unwrap_or_default(),
            company_offices: parse_offices(&opt("COMPANY_OFFICES").unwrap_or_else(|| DEFAULT_OFFICES.into())),
            payment_info: opt("PAYMENT_INFO").unwrap_or_default(),
            payment_info_personal: opt("PAYMENT_INFO_PERSONAL").unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::unquote;

    #[test]
    fn strips_one_pair_of_outer_quotes() {
        assert_eq!(unquote("\"Wise Zone <a@b.id>\""), "Wise Zone <a@b.id>");
        assert_eq!(unquote("'x'"), "x");
        assert_eq!(unquote("Artawise@2023"), "Artawise@2023");
        assert_eq!(unquote("\""), "\"");
        assert!("Wise Zone <a@b.id>".parse::<lettre::message::Mailbox>().is_ok());
        assert!("\"Wise Zone <a@b.id>\"".parse::<lettre::message::Mailbox>().is_err());
    }

    #[test]
    fn offices_parse() {
        let o = super::parse_offices(super::DEFAULT_OFFICES);
        assert_eq!(o.len(), 3);
        assert_eq!(o[2].0, "NOC");
        assert!(super::parse_offices("bad;;A|B").len() == 1);
    }
}
