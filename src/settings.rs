//! Company settings kept in the database and edited by a superuser (Settings page): letterhead contacts,
//! offices, NPWP, payment accounts and payment terms per service line. Until the first save the values come
//! from the environment (`COMPANY_*`, `PAYMENT_INFO*`, `DUE_DAYS_*`).

use crate::config::Config;
use crate::error::AppResult;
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
    pub website: String,
    pub npwp: String,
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

impl CompanySettings {
    pub fn from_config(cfg: &Config) -> Self {
        Self {
            phone: cfg.company_phone.clone(),
            email_billing: cfg.company_email.clone(),
            email_sales: String::new(),
            email_finance: String::new(),
            email_procurement: String::new(),
            website: cfg.company_website.clone(),
            npwp: cfg.company_npwp.clone(),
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

/// Env values use `;` between lines; the settings page stores one item per line.
fn lines(s: &str) -> String {
    s.split(['\n', ';']).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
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
            website: "w".into(),
            npwp: String::new(),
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
