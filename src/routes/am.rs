//! Manajer akun: tiap pelanggan dan prospek dipegang satu orang. Sales hanya melihat pegangannya sendiri;
//! memindahkan hanya C level dan Direktur.

use std::collections::HashSet;

use axum::extract::{Path, State};
use axum::response::Response;
use axum::Form;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::auth::{CurrentUser, Staff};
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::state::AppState;
use crate::util::audit;

/// Sales tanpa divisi lain: hanya data pegangannya sendiri.
pub fn own_only(u: &CurrentUser) -> bool {
    let c = &u.caps;
    u.is_staff && c.sales && !(c.approve || c.finance || c.noc || c.legal || c.procurement)
}

/// Halaman atau berkas milik pelanggan orang lain (dianggap tidak ada).
pub async fn hidden(db: &PgPool, user: Uuid, path: &str) -> AppResult<bool> {
    let path = path.strip_prefix("/api/v1").unwrap_or(path);
    const RULES: &[(&str, &str)] = &[
        ("/backend/customers/", "SELECT account_manager_id IS NOT DISTINCT FROM $2 FROM customers WHERE id = $1"),
        ("/backend/sales/prospects/", "SELECT account_manager_id IS NOT DISTINCT FROM $2 FROM prospects WHERE id = $1"),
        ("/backend/billing/", "SELECT COALESCE(c.account_manager_id, p.account_manager_id) IS NOT DISTINCT FROM $2 FROM billing_documents d LEFT JOIN customers c ON c.id = d.customer_id LEFT JOIN prospects p ON p.id = d.prospect_id WHERE d.id = $1"),
        ("/files/billing/", "SELECT COALESCE(c.account_manager_id, p.account_manager_id) IS NOT DISTINCT FROM $2 FROM billing_documents d LEFT JOIN customers c ON c.id = d.customer_id LEFT JOIN prospects p ON p.id = d.prospect_id WHERE d.id = $1"),
        ("/files/attachment/", "SELECT COALESCE(c.account_manager_id, p.account_manager_id) IS NOT DISTINCT FROM $2 FROM billing_attachments a JOIN billing_documents d ON d.id = a.document_id LEFT JOIN customers c ON c.id = d.customer_id LEFT JOIN prospects p ON p.id = d.prospect_id WHERE a.id = $1"),
        ("/files/tax-invoice/", "SELECT c.account_manager_id IS NOT DISTINCT FROM $2 FROM billing_documents d JOIN customers c ON c.id = d.customer_id WHERE d.id = $1"),
        ("/backend/docs/", "SELECT c.account_manager_id IS NOT DISTINCT FROM $2 FROM service_docs s JOIN customers c ON c.id = s.customer_id WHERE s.id = $1"),
        ("/files/docs/", "SELECT c.account_manager_id IS NOT DISTINCT FROM $2 FROM service_docs s JOIN customers c ON c.id = s.customer_id WHERE s.id = $1"),
        ("/files/legal/", "SELECT c.account_manager_id IS NOT DISTINCT FROM $2 FROM legal_documents l JOIN customers c ON c.id = l.customer_id WHERE l.id = $1"),
        ("/backend/orders/", "SELECT c.account_manager_id IS NOT DISTINCT FROM $2 FROM pre_orders o JOIN customers c ON c.id = o.customer_id WHERE o.id = $1"),
        ("/backend/inquiries/", "SELECT c.account_manager_id IS NOT DISTINCT FROM $2 FROM service_inquiries i JOIN customers c ON c.id = i.customer_id WHERE i.id = $1"),
        ("/backend/sales/followups/", "SELECT c.account_manager_id IS NOT DISTINCT FROM $2 FROM sales_followups f JOIN customers c ON c.id = f.customer_id WHERE f.id = $1"),
    ];
    for (prefix, sql) in RULES {
        let Some(rest) = path.strip_prefix(prefix) else { continue };
        let Ok(id) = Uuid::parse_str(rest.split('/').next().unwrap_or("")) else { continue };
        let mine: Option<bool> = sqlx::query_scalar(sql).bind(id).bind(user).fetch_optional(db).await?;
        return Ok(mine == Some(false));
    }
    Ok(false)
}

/// Saringan daftar. `None` = tidak dibatasi.
pub struct Scope {
    customers: HashSet<Uuid>,
    prospects: HashSet<Uuid>,
}

impl Scope {
    pub async fn load(db: &PgPool, u: &CurrentUser) -> AppResult<Option<Scope>> {
        if !own_only(u) {
            return Ok(None);
        }
        let customers: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM customers WHERE account_manager_id = $1").bind(u.id).fetch_all(db).await?;
        let prospects: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM prospects WHERE account_manager_id = $1").bind(u.id).fetch_all(db).await?;
        Ok(Some(Scope { customers: customers.into_iter().collect(), prospects: prospects.into_iter().collect() }))
    }
    pub fn customer(&self, id: Uuid) -> bool {
        self.customers.contains(&id)
    }
    pub fn either(&self, customer: Option<Uuid>, prospect: Option<Uuid>) -> bool {
        match customer {
            Some(c) => self.customer(c),
            None => prospect.is_some_and(|p| self.prospects.contains(&p)),
        }
    }
    /// Nilai pilihan "c:<id>" / "p:<id>" di form penawaran.
    pub fn value(&self, v: &str) -> bool {
        match v.split_once(':').and_then(|(k, id)| Uuid::parse_str(id).ok().map(|id| (k, id))) {
            Some(("c", id)) => self.customer(id),
            Some(("p", id)) => self.prospects.contains(&id),
            _ => false,
        }
    }
}

// ───────────── Cek dobel ─────────────

/// "PT. Maju Jaya, Tbk" dan "maju jaya" sama.
fn name_key(s: &str) -> String {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !matches!(*w, "pt" | "cv" | "tbk" | "persero" | "ud" | "pd"))
        .collect()
}

/// Domain email kantor; layanan email umum tidak dihitung.
fn office_domain(email: &str) -> Option<String> {
    let d = email.split_once('@')?.1.trim().to_lowercase();
    const PUBLIC: [&str; 14] = ["gmail.com", "googlemail.com", "yahoo.com", "yahoo.co.id", "ymail.com", "rocketmail.com", "hotmail.com", "outlook.com", "live.com", "icloud.com", "proton.me", "protonmail.com", "example.com", "demo.example.com"];
    (!d.is_empty() && !PUBLIC.contains(&d.as_str())).then_some(d)
}

fn phone_key(s: &str) -> Option<String> {
    let d: String = s.chars().filter(char::is_ascii_digit).collect();
    let d = d.strip_prefix("62").unwrap_or(&d).trim_start_matches('0').to_string();
    (d.len() >= 8).then_some(d)
}

#[derive(sqlx::FromRow)]
struct Held {
    am: Option<Uuid>,
    kind: String,
    name: String,
    email: String,
    phone: String,
}

/// Sudah dipegang manajer akun lain? Perusahaan: nama, domain email kantor, telepon. Perorangan: email, telepon.
pub async fn taken(db: &PgPool, me: Uuid, kind: &str, name: &str, email: &str, phone: &str) -> AppResult<bool> {
    let held: Vec<Held> = sqlx::query_as(
        "SELECT account_manager_id AS am, customer_type::text AS kind, COALESCE(company_name, full_name, '') AS name, verified_email AS email, COALESCE(phone, '') AS phone FROM customers
         UNION ALL SELECT c.account_manager_id, c.customer_type::text, COALESCE(c.company_name, c.full_name, ''), k.email, COALESCE(k.phone, '') FROM customer_contacts k JOIN customers c ON c.id = k.customer_id
         UNION ALL SELECT account_manager_id, customer_type::text, name, email, phone FROM prospects WHERE status <> 'LOST'
         UNION ALL SELECT account_manager_id, customer_type::text, display_name, email, COALESCE(phone, '') FROM client_invitations WHERE accepted_at IS NULL AND revoked_at IS NULL AND expires_at > now()",
    )
    .fetch_all(db)
    .await?;
    let email = email.trim().to_lowercase();
    let (n, d, p) = (name_key(name), office_domain(&email), phone_key(phone));
    Ok(held.iter().filter(|h| h.am != Some(me)).any(|h| {
        h.email.eq_ignore_ascii_case(&email)
            || (p.is_some() && phone_key(&h.phone) == p)
            || (kind == "ENT" && h.kind == "ENT" && ((!n.is_empty() && name_key(&h.name) == n) || (d.is_some() && office_domain(&h.email) == d)))
    }))
}

pub fn taken_message(kind: &str) -> &'static str {
    if kind == "ENT" {
        "Company already registered: it is handled by another account manager. Contact C Level or the Director if it needs to be moved."
    } else {
        "Person already registered: handled by another account manager. Contact C Level or the Director if it needs to be moved."
    }
}

/// NPWP baru ada saat pendaftaran: kalau sama dengan pelanggan lain, beri tahu C level dan Direktur.
pub async fn flag_npwp(db: &PgPool, customer: Uuid, name: &str) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO notifications (user_id, title, body, link)
         SELECT u.id, 'Same NPWP as another customer', $2, '/backend/customers/' || $1
           FROM users u WHERE u.disabled_at IS NULL AND u.staff_level IN ('ADMINISTRATOR', 'CLEVEL')
            AND EXISTS (SELECT 1 FROM customers a JOIN customers b ON b.id <> a.id AND b.npwp_number = a.npwp_number WHERE a.id = $1 AND a.npwp_number <> '')",
    )
    .bind(customer)
    .bind(name)
    .execute(db)
    .await?;
    Ok(())
}

// ───────────── Pilih & pindahkan ─────────────

#[derive(Serialize, sqlx::FromRow)]
pub struct Person {
    pub id: Uuid,
    pub name: String,
}

/// Sales yang bisa memegang pelanggan.
pub async fn sales_staff(db: &PgPool) -> AppResult<Vec<Person>> {
    Ok(sqlx::query_as("SELECT id, COALESCE(NULLIF(full_name, ''), email) AS name FROM users WHERE disabled_at IS NULL AND 'SALES' = ANY(divisions) ORDER BY 2").fetch_all(db).await?)
}

pub async fn name_of(db: &PgPool, id: Option<Uuid>) -> AppResult<Option<Person>> {
    Ok(sqlx::query_as("SELECT id, COALESCE(NULLIF(full_name, ''), email) AS name FROM users WHERE id = $1").bind(id).fetch_optional(db).await?)
}

/// Pilihan di form: kosong = saya sendiri. Sales selalu dirinya sendiri.
pub async fn chosen(db: &PgPool, u: &CurrentUser, value: &str) -> AppResult<Uuid> {
    if !u.caps.sales || u.caps.approve {
        if let Ok(id) = Uuid::parse_str(value.trim()) {
            if sales_staff(db).await?.iter().any(|p| p.id == id) {
                return Ok(id);
            }
        }
    }
    Ok(u.id)
}

#[derive(Deserialize)]
pub struct MoveForm {
    account_manager: Uuid,
}

async fn check_move(state: &AppState, u: &CurrentUser, to: Uuid, back: &str) -> AppResult<()> {
    if !u.caps.approve {
        return Err(AppError::flash(back, "Only C Level or the Director can move an account manager."));
    }
    if !sales_staff(&state.db).await?.iter().any(|p| p.id == to) {
        return Err(AppError::flash(back, "Choose an active sales staff member."));
    }
    Ok(())
}

async fn announce(state: &AppState, to: Uuid, name: &str, link: &str) -> AppResult<()> {
    sqlx::query("INSERT INTO notifications (user_id, title, body, link) VALUES ($1, 'You are now the account manager', $2, $3)").bind(to).bind(name).bind(link).execute(&state.db).await?;
    Ok(())
}

pub async fn move_customer(State(state): State<AppState>, Staff(u): Staff, Path(id): Path<Uuid>, Form(f): Form<MoveForm>) -> AppResult<Response> {
    let back = format!("/backend/customers/{id}");
    check_move(&state, &u, f.account_manager, &back).await?;
    let mut tx = state.db.begin().await?;
    let row: Option<(Option<Uuid>, String)> = sqlx::query_as("SELECT account_manager_id, COALESCE(company_name, full_name, customer_code) FROM customers WHERE id = $1 FOR UPDATE").bind(id).fetch_optional(&mut *tx).await?;
    let (from, name) = row.ok_or(AppError::NotFound)?;
    sqlx::query("UPDATE customers SET account_manager_id = $2 WHERE id = $1").bind(id).bind(f.account_manager).execute(&mut *tx).await?;
    sqlx::query("UPDATE prospects SET account_manager_id = $2 WHERE customer_id = $1").bind(id).bind(f.account_manager).execute(&mut *tx).await?;
    audit(&mut *tx, Some(u.id), Some(&u.email), "customer.manager_changed", "customer", Some(id), Some(serde_json::json!({ "from": from, "to": f.account_manager }))).await?;
    tx.commit().await?;
    announce(&state, f.account_manager, &name, &back).await?;
    Ok(redirect_ok(&back, "Account manager moved."))
}

pub async fn move_prospect(State(state): State<AppState>, Staff(u): Staff, Path(id): Path<Uuid>, Form(f): Form<MoveForm>) -> AppResult<Response> {
    let back = format!("/backend/sales/prospects/{id}");
    check_move(&state, &u, f.account_manager, &back).await?;
    let mut tx = state.db.begin().await?;
    let row: Option<(Option<Uuid>, String, Option<Uuid>)> = sqlx::query_as("SELECT account_manager_id, name, customer_id FROM prospects WHERE id = $1 FOR UPDATE").bind(id).fetch_optional(&mut *tx).await?;
    let (from, name, customer) = row.ok_or(AppError::NotFound)?;
    sqlx::query("UPDATE prospects SET account_manager_id = $2 WHERE id = $1").bind(id).bind(f.account_manager).execute(&mut *tx).await?;
    sqlx::query("UPDATE client_invitations SET account_manager_id = $2 WHERE prospect_id = $1 AND accepted_at IS NULL").bind(id).bind(f.account_manager).execute(&mut *tx).await?;
    sqlx::query("UPDATE customers SET account_manager_id = $2 WHERE id = $1").bind(customer).bind(f.account_manager).execute(&mut *tx).await?;
    audit(&mut *tx, Some(u.id), Some(&u.email), "prospect.manager_changed", "prospect", Some(id), Some(serde_json::json!({ "from": from, "to": f.account_manager }))).await?;
    tx.commit().await?;
    announce(&state, f.account_manager, &name, &back).await?;
    Ok(redirect_ok(&back, "Account manager moved."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_keys() {
        assert_eq!(name_key("PT. Maju Jaya, Tbk"), name_key("maju  jaya"));
        assert_eq!(phone_key("+62 812-0000-0000"), phone_key("081200000000"));
        assert_eq!(office_domain("a@gmail.com"), None);
        assert_eq!(office_domain("a@majujaya.co.id").as_deref(), Some("majujaya.co.id"));
    }
}
