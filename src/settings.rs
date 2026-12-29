//! Company settings kept in the database and edited by a superuser (Settings page): letterhead contacts,
//! offices, NPWP, payment accounts and payment terms per service line. Until the first save the values come
//! from the environment (`COMPANY_*`, `PAYMENT_INFO*`, `DUE_DAYS_*`).

use crate::config::{Config, SmtpConfig};
use crate::error::AppResult;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

const KEY: &str = "company";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Office {
    pub label: String,
    pub address: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CompanySettings {
    pub phone: String,
    /// Billing: on invoices.
    #[serde(alias = "email")]
    pub email_billing: String,
    /// Sales: on quotations, and the reply address of emailed quotations. Empty = billing.
    #[serde(default)]
    pub email_sales: String,
    /// Finance: where customers send payment proofs (printed in the payment block). Empty = billing.
    #[serde(default)]
    pub email_finance: String,
    /// Procurement: on purchase orders to vendors. Empty = billing.
    #[serde(default)]
    pub email_procurement: String,
    /// Legal: kop SOF, SPK, Berita Acara Aktivasi/Serah Terima, MSA. Empty = billing.
    #[serde(default)]
    pub email_legal: String,
    pub website: String,
    pub npwp: String,
    /// Nama badan hukum di semua dokumen dan email. Kosong = nama bawaan.
    #[serde(default)]
    pub legal_name: String,
    /// ASN kita untuk peering, dicetak di SOF dan SAC IP Transit.
    #[serde(default)]
    pub peering_asn: String,
    /// Titik interkoneksi Wise Network (dipisah koma): pilihan di permintaan layanan dan dicetak di S&K.
    #[serde(default)]
    pub interconnect_points: String,
    /// Persentase setoran BHP dan USO bawaan, dicetak di SOF Internet Partnership (bisa diganti per SOF).
    #[serde(default)]
    pub partner_bhp_pct: String,
    #[serde(default)]
    pub partner_uso_pct: String,
    /// Kontak gangguan 24 jam, dicetak di SHC. Kosong = telepon / email legal.
    #[serde(default)]
    pub noc_phone: String,
    #[serde(default)]
    pub noc_email: String,
    /// Tingkat eskalasi: satu per baris "Penanggung jawab | No. HP | Naik setelah".
    #[serde(default)]
    pub escalation: String,
    pub offices: Vec<Office>,
    /// Enterprise (berfaktur) invoices: company bank accounts, one per line.
    pub payment_info: String,
    /// Personal (non-faktur) invoices: the director's personal accounts, one per line.
    pub payment_info_personal: String,
    pub due_cloud: i64,
    pub due_network: i64,
    pub due_managed: i64,
    pub due_merged: i64,
}

/// Empty, or a percentage from 0 to 100 ("1,25" and "1.25" are both accepted).
pub fn valid_pct(v: &str) -> bool {
    let v = v.trim();
    v.is_empty() || v.replace(',', ".").parse::<f64>().is_ok_and(|n| (0.0..=100.0).contains(&n))
}

impl CompanySettings {
    pub fn from_config(cfg: &Config) -> Self {
        Self {
            phone: cfg.company_phone.clone(),
            email_billing: cfg.company_email.clone(),
            email_sales: String::new(),
            email_finance: String::new(),
            email_procurement: String::new(),
            email_legal: String::new(),
            website: cfg.company_website.clone(),
            npwp: cfg.company_npwp.clone(),
            legal_name: String::new(),
            peering_asn: String::new(),
            interconnect_points: String::new(),
            partner_bhp_pct: String::new(),
            partner_uso_pct: String::new(),
            noc_phone: String::new(),
            noc_email: String::new(),
            escalation: String::new(),
            offices: cfg.company_offices.iter().map(|(l, a)| Office { label: l.clone(), address: a.clone() }).collect(),
            payment_info: lines(&cfg.payment_info),
            payment_info_personal: lines(&cfg.payment_info_personal),
            due_cloud: cfg.due_days_cloud,
            due_network: cfg.due_days_network,
            due_managed: cfg.due_days_managed,
            due_merged: cfg.due_days_merged,
        }
    }

    /// Saved settings, or the environment defaults when nothing has been saved yet.
    pub async fn load(db: &PgPool, cfg: &Config) -> AppResult<Self> {
        let saved: Option<sqlx::types::Json<CompanySettings>> =
            sqlx::query_scalar("SELECT value FROM app_settings WHERE key = $1").bind(KEY).fetch_optional(db).await?;
        Ok(saved.map(|j| j.0).unwrap_or_else(|| Self::from_config(cfg)))
    }

    pub async fn save(&self, db: &PgPool, by: uuid::Uuid) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO app_settings (key, value, updated_by) VALUES ($1, $2, $3)
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_by = EXCLUDED.updated_by, updated_at = now()",
        )
        .bind(KEY)
        .bind(sqlx::types::Json(self))
        .bind(by)
        .execute(db)
        .await?;
        Ok(())
    }

    /// The email printed on a document's letterhead: sales for quotations, procurement for purchase orders,
    /// billing otherwise.
    pub fn letterhead_email(&self, doc_type: &str) -> &str {
        match doc_type {
            "QUO" => self.sales_email(),
            "PO" => self.procurement_email(),
            _ => &self.email_billing,
        }
    }

    pub fn sales_email(&self) -> &str {
        if self.email_sales.is_empty() { &self.email_billing } else { &self.email_sales }
    }

    pub fn finance_email(&self) -> &str {
        if self.email_finance.is_empty() { &self.email_billing } else { &self.email_finance }
    }

    pub fn legal_name(&self) -> String {
        let n = self.legal_name.trim();
        if n.is_empty() { crate::render::BRAND_LEGAL.to_string() } else { n.to_string() }
    }
    /// Nama penjual yang dicetak: badan hukum untuk perusahaan, kosong untuk perorangan.
    pub fn seller_name(&self, enterprise: bool) -> String {
        if enterprise {
            return self.legal_name();
        }
        String::new()
    }
    pub fn legal_email(&self) -> String {
        if self.email_legal.is_empty() { self.email_billing.clone() } else { self.email_legal.clone() }
    }

    pub fn procurement_email(&self) -> &str {
        if self.email_procurement.is_empty() { &self.email_billing } else { &self.email_procurement }
    }

    /// Due-date offset for an invoice of the given service line (`None` = merged / general).
    pub fn due_days(&self, line: Option<&str>) -> i64 {
        match line {
            Some("CLOUD") => self.due_cloud,
            Some("NETWORK") => self.due_network,
            Some("MANAGED") => self.due_managed,
            _ => self.due_merged,
        }
    }

    /// Payment instruction lines (blank lines dropped).
    pub fn payment_lines(&self, enterprise: bool) -> Vec<String> {
        let src = if enterprise { &self.payment_info } else { &self.payment_info_personal };
        src.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
    }
}

// ───────────── Email servers (SMTP), one per company mailbox ─────────────

const SMTP_KEY: &str = "smtp_profiles";

/// Which company mailbox an email is sent from. System emails (invitations, password resets, notifications) and
/// any mailbox that is not set up go out through the no-reply server from the environment (`SMTP_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mailbox {
    /// Invoices.
    Billing,
    /// Quotations.
    Sales,
    /// Payment confirmations.
    Finance,
    /// Purchase orders to vendors.
    Procurement,
    /// Subscription forms, work orders, certificates and agreements.
    Legal,
}

impl Mailbox {
    pub const ALL: [Mailbox; 5] = [Mailbox::Billing, Mailbox::Sales, Mailbox::Finance, Mailbox::Procurement, Mailbox::Legal];

    pub fn key(self) -> &'static str {
        match self {
            Mailbox::Billing => "billing",
            Mailbox::Sales => "sales",
            Mailbox::Finance => "finance",
            Mailbox::Procurement => "procurement",
            Mailbox::Legal => "legal",
        }
    }

    pub fn parse(v: &str) -> Option<Mailbox> {
        Mailbox::ALL.into_iter().find(|m| m.key() == v)
    }

    /// The address this mailbox sends from (sales, finance and procurement addresses fall back to billing).
    pub fn address(self, c: &CompanySettings) -> String {
        match self {
            Mailbox::Billing => c.email_billing.clone(),
            Mailbox::Sales => c.sales_email().to_string(),
            Mailbox::Finance => c.finance_email().to_string(),
            Mailbox::Procurement => c.procurement_email().to_string(),
            Mailbox::Legal => c.legal_email(),
        }
    }
}

/// SMTP account of one company mailbox. An empty username logs in with the mailbox address.
/// The password is stored encrypted and never shown again.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SmtpProfile {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub security: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password_enc: String,
}

fn default_interval() -> u64 {
    DEFAULT_EMAIL_INTERVAL_SECS
}

/// Seconds between two emails from the same account (1–60).
pub const DEFAULT_EMAIL_INTERVAL_SECS: u64 = 3;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SmtpProfiles {
    /// Seconds between two emails sent through the same account (each mailbox and no-reply separately).
    #[serde(default = "default_interval")]
    pub interval_secs: u64,
    #[serde(default)]
    pub billing: Option<SmtpProfile>,
    #[serde(default)]
    pub sales: Option<SmtpProfile>,
    #[serde(default)]
    pub finance: Option<SmtpProfile>,
    #[serde(default)]
    pub procurement: Option<SmtpProfile>,
    #[serde(default)]
    pub legal: Option<SmtpProfile>,
}

impl Default for SmtpProfiles {
    fn default() -> Self {
        Self { interval_secs: DEFAULT_EMAIL_INTERVAL_SECS, billing: None, sales: None, finance: None, procurement: None, legal: None }
    }
}

impl SmtpProfiles {
    pub async fn load(db: &PgPool) -> AppResult<Self> {
        let saved: Option<sqlx::types::Json<SmtpProfiles>> =
            sqlx::query_scalar("SELECT value FROM app_settings WHERE key = $1").bind(SMTP_KEY).fetch_optional(db).await?;
        Ok(saved.map(|j| j.0).unwrap_or_default())
    }

    pub async fn save(&self, db: &PgPool, by: uuid::Uuid) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO app_settings (key, value, updated_by) VALUES ($1, $2, $3)
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_by = EXCLUDED.updated_by, updated_at = now()",
        )
        .bind(SMTP_KEY)
        .bind(sqlx::types::Json(self))
        .bind(by)
        .execute(db)
        .await?;
        Ok(())
    }

    pub fn get(&self, m: Mailbox) -> Option<&SmtpProfile> {
        match m {
            Mailbox::Billing => self.billing.as_ref(),
            Mailbox::Sales => self.sales.as_ref(),
            Mailbox::Finance => self.finance.as_ref(),
            Mailbox::Procurement => self.procurement.as_ref(),
            Mailbox::Legal => self.legal.as_ref(),
        }
    }

    pub fn set(&mut self, m: Mailbox, p: Option<SmtpProfile>) {
        match m {
            Mailbox::Billing => self.billing = p,
            Mailbox::Sales => self.sales = p,
            Mailbox::Finance => self.finance = p,
            Mailbox::Procurement => self.procurement = p,
            Mailbox::Legal => self.legal = p,
        }
    }

    /// The mailbox's own SMTP account when it is set up and switched on.
    pub fn own(&self, m: Mailbox, company: &CompanySettings, secret: &str) -> Option<SmtpConfig> {
        let p = self.get(m).filter(|p| p.enabled && !p.host.is_empty())?;
        let address = m.address(company);
        Some(SmtpConfig {
            host: p.host.clone(),
            port: p.port,
            username: if p.username.is_empty() { address.clone() } else { p.username.clone() },
            password: open_secret(secret, &p.password_enc).unwrap_or_default(),
            from: format!("Wise Zone <{address}>"),
            security: p.security.clone(),
        })
    }
}

/// Where an email goes out: the mailbox's own account, else the no-reply server (`SMTP_*`).
/// Returns the SMTP config and a label for the audit log ("sales", "no-reply", …).
pub async fn smtp_route(state: &AppState, m: Option<Mailbox>) -> (Option<SmtpConfig>, &'static str) {
    if let Some(m) = m {
        let profiles = SmtpProfiles::load(&state.db).await.unwrap_or_default();
        let company = CompanySettings::load(&state.db, &state.cfg).await.unwrap_or_else(|_| CompanySettings::from_config(&state.cfg));
        if let Some(c) = profiles.own(m, &company, &state.cfg.app_secret) {
            return (Some(c), m.key());
        }
    }
    (state.cfg.smtp.clone(), "no-reply")
}

/// Whether system emails can be sent at all (the no-reply server is configured).
pub fn noreply_configured(state: &AppState) -> bool {
    state.cfg.smtp.is_some()
}

fn secret_key(secret: &str) -> chacha20poly1305::Key {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(format!("wisezone/smtp-password/v1|{secret}").as_bytes());
    *chacha20poly1305::Key::from_slice(&digest)
}

/// Encrypts a secret for storage: base64(nonce || ciphertext).
pub fn seal_secret(secret: &str, plain: &str) -> String {
    use base64::Engine;
    use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng};
    use chacha20poly1305::ChaCha20Poly1305;
    if plain.is_empty() {
        return String::new();
    }
    let cipher = ChaCha20Poly1305::new(&secret_key(secret));
    let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
    let mut out = nonce.to_vec();
    out.extend(cipher.encrypt(&nonce, plain.as_bytes()).unwrap_or_default());
    base64::engine::general_purpose::STANDARD.encode(out)
}

pub fn open_secret(secret: &str, sealed: &str) -> Option<String> {
    use base64::Engine;
    use chacha20poly1305::aead::{Aead, KeyInit};
    use chacha20poly1305::{ChaCha20Poly1305, Nonce};
    let raw = base64::engine::general_purpose::STANDARD.decode(sealed).ok()?;
    if raw.len() < 13 {
        return None;
    }
    let (nonce, ct) = raw.split_at(12);
    let plain = ChaCha20Poly1305::new(&secret_key(secret)).decrypt(Nonce::from_slice(nonce), ct).ok()?;
    String::from_utf8(plain).ok()
}

/// Token webhook Uptime Kuma: yang disimpan dari portal (terenkripsi), kalau kosong pakai env.
pub async fn kuma_token(state: &AppState) -> Option<String> {
    let sealed: Option<String> = sqlx::query_scalar("SELECT value->>'token_enc' FROM app_settings WHERE key = 'uptime_kuma'")
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
    sealed.and_then(|s| open_secret(&state.cfg.app_secret, &s)).or_else(|| state.cfg.kuma_webhook_secret.clone())
}

/// Env values use `;` between lines; the settings page stores one item per line.
fn lines(s: &str) -> String {
    s.split(['\n', ';']).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Titik interkoneksi dirangkai untuk kalimat S&K.
pub fn points_text(v: &str) -> String {
    let text = crate::routes::billing_pdf::join_or(&interconnect_list(v));
    if text.is_empty() { "titik yang disepakati".into() } else { text }
}

/// Daftar titik interkoneksi dari Pengaturan.
pub fn interconnect_list(v: &str) -> Vec<String> {
    v.split(',').map(|x| x.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|x| !x.is_empty()).collect()
}

/// Maintenance mode, switched on from Settings (`app_settings` key `maintenance`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Maintenance {
    pub on: bool,
    pub until: String,
    pub note: String,
}

impl Maintenance {
    /// The saved switch; `MAINTENANCE_UNTIL` in the server environment turns it on regardless.
    pub async fn load(db: &PgPool) -> AppResult<Self> {
        let saved: Option<sqlx::types::Json<Maintenance>> = sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'maintenance'").fetch_optional(db).await?;
        Ok(saved.map(|j| j.0).unwrap_or_default())
    }

    pub async fn save(&self, db: &PgPool, by: uuid::Uuid) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO app_settings (key, value, updated_by) VALUES ('maintenance', $1, $2)
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_by = EXCLUDED.updated_by, updated_at = now()",
        )
        .bind(sqlx::types::Json(self))
        .bind(by)
        .execute(db)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> CompanySettings {
        CompanySettings {
            phone: "1".into(),
            email_billing: "billing@b.c".into(),
            email_sales: String::new(),
            email_finance: String::new(),
            email_procurement: "po@b.c".into(),
            email_legal: String::new(),
            website: "w".into(),
            npwp: String::new(),
            legal_name: String::new(),
            peering_asn: String::new(),
            interconnect_points: String::new(),
            partner_bhp_pct: String::new(),
            partner_uso_pct: String::new(),
            noc_phone: String::new(),
            noc_email: String::new(),
            escalation: String::new(),
            offices: vec![],
            payment_info: "BCA 1\nBRI 2\n\n".into(),
            payment_info_personal: String::new(),
            due_cloud: 7,
            due_network: 14,
            due_managed: 21,
            due_merged: 7,
        }
    }

    #[test]
    fn smtp_password_round_trip() {
        let k = "x".repeat(40);
        let sealed = seal_secret(&k, "s3cret!");
        assert_ne!(sealed, "s3cret!");
        assert_eq!(open_secret(&k, &sealed).as_deref(), Some("s3cret!"));
        assert!(open_secret(&"y".repeat(40), &sealed).is_none());
        assert_eq!(seal_secret(&k, ""), "");
    }

    #[test]
    fn personal_documents_leave_seller_blank() {
        let s = sample();
        assert!(s.seller_name(false).is_empty());
        assert!(!s.seller_name(true).is_empty());
    }

    #[test]
    fn due_days_per_line() {
        let s = sample();
        assert_eq!(s.due_days(Some("NETWORK")), 14);
        assert_eq!(s.due_days(Some("MANAGED")), 21);
        assert_eq!(s.due_days(None), 7);
    }

    #[test]
    fn emails_fall_back_to_billing() {
        let s = sample();
        assert_eq!(s.letterhead_email("INV"), "billing@b.c");
        assert_eq!(s.letterhead_email("QUO"), "billing@b.c");
        assert_eq!(s.letterhead_email("PO"), "po@b.c");
        assert_eq!(s.finance_email(), "billing@b.c");
        let old: CompanySettings = serde_json::from_str(r#"{"phone":"1","email":"old@b.c","website":"w","npwp":"","offices":[],"payment_info":"","payment_info_personal":"","due_cloud":7,"due_network":14,"due_managed":21,"due_merged":7}"#).unwrap();
        assert_eq!(old.email_billing, "old@b.c");
    }

    #[test]
    fn payment_lines_skip_blanks() {
        assert_eq!(sample().payment_lines(true), vec!["BCA 1", "BRI 2"]);
        assert!(sample().payment_lines(false).is_empty());
        assert_eq!(lines("A;B\nC"), "A\nB\nC");
    }
}
