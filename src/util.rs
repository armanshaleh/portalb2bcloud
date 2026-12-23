//! Small shared helpers: audit log, multipart parsing, input normalisation.

use crate::error::{AppError, AppResult};
use crate::storage::{Upload, MAX_UPLOAD_BYTES};
use axum::extract::Multipart;
use chrono::NaiveDate;
use serde_json::Value as Json;
use sqlx::PgExecutor;
use std::collections::HashMap;
use uuid::Uuid;

pub async fn audit<'e>(
    db: impl PgExecutor<'e>,
    actor_id: Option<Uuid>,
    actor_email: Option<&str>,
    action: &str,
    entity_type: &str,
    entity_id: Option<Uuid>,
    details: Option<Json>,
) -> AppResult<()> {
    sqlx::query("INSERT INTO audit_logs (actor_id, actor_email, action, entity_type, entity_id, details) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(actor_id)
        .bind(actor_email)
        .bind(action)
        .bind(entity_type)
        .bind(entity_id)
        .bind(details)
        .execute(db)
        .await?;
    Ok(())
}

/// Parsed multipart form: text fields plus uploaded files (empty file inputs are skipped).
#[derive(Default)]
pub struct FormData {
    pub fields: HashMap<String, String>,
    pub files: Vec<Upload>,
}

impl FormData {
    pub fn text(&self, k: &str) -> String {
        self.fields.get(k).map(|s| s.trim().to_string()).unwrap_or_default()
    }
    pub fn opt(&self, k: &str) -> Option<String> {
        Some(self.text(k)).filter(|s| !s.is_empty())
    }
    /// A `<input type="date">` value (YYYY-MM-DD).
    pub fn date(&self, k: &str) -> Option<chrono::NaiveDate> {
        chrono::NaiveDate::parse_from_str(&self.text(k), "%Y-%m-%d").ok()
    }
    pub fn file(&self, field: &str) -> Option<&Upload> {
        self.files.iter().find(|f| f.field == field)
    }
}

pub async fn read_multipart(mut mp: Multipart, back: &str) -> AppResult<FormData> {
    let mut out = FormData::default();
    let too_big = || AppError::flash(back, "A file exceeds the 10 MB limit.");
    while let Some(field) = mp.next_field().await.map_err(|_| too_big())? {
        let name = field.name().unwrap_or_default().to_string();
        match field.file_name().map(str::to_string) {
            Some(file_name) => {
                let bytes = field.bytes().await.map_err(|_| too_big())?;
                if bytes.is_empty() || file_name.is_empty() {
                    continue;
                }
                if bytes.len() > MAX_UPLOAD_BYTES {
                    return Err(too_big());
                }
                out.files.push(Upload { field: name, file_name, bytes: bytes.to_vec() });
            }
            None => {
                let text = field.text().await.map_err(|_| AppError::flash(back, "The form could not be read."))?;
                if text.len() > 20_000 {
                    return Err(AppError::flash(back, "A field is too long."));
                }
                out.fields.insert(name, text);
            }
        }
    }
    Ok(out)
}

pub fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

/// Parses a rupiah amount typed by staff ("1.500.000", "1500000", "1,500,000").
pub fn parse_money(s: &str) -> Option<i64> {
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || s.contains('-') {
        return None;
    }
    digits.parse::<i64>().ok().filter(|v| *v <= 10_000_000_000_000)
}

pub fn len_between(s: &str, min: usize, max: usize) -> bool {
    let n = s.trim().chars().count();
    n >= min && n <= max
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn money_parsing() {
        assert_eq!(parse_money("1.500.000"), Some(1_500_000));
        assert_eq!(parse_money("Rp 2,000"), Some(2000));
        assert_eq!(parse_money("-5"), None);
        assert_eq!(parse_money(""), None);
    }
}

/// Phone numbers: digits with optional +, spaces, dashes, dots, slashes and parentheses; 6–32 chars.
pub fn valid_phone(s: &str) -> bool {
    let s = s.trim();
    let digits = s.chars().filter(char::is_ascii_digit).count();
    (6..=32).contains(&s.chars().count()) && digits >= 6 && s.chars().all(|c| c.is_ascii_digit() || " +-./()".contains(c))
}

/// Stored form of a phone number: "+62 812-7777-4860". Numbers already written with "+" are kept.
pub fn intl_phone(s: &str) -> String {
    let s = s.trim();
    if s.is_empty() || s.starts_with('+') {
        return s.to_string();
    }
    format!("+62 {}", s.trim_start_matches('0'))
}

/// NPWP as stored: digits only; the old 15-digit format gets its leading zero.
pub fn clean_npwp(s: &str) -> Option<String> {
    let d: String = s.chars().filter(char::is_ascii_digit).collect();
    match d.len() {
        15 => Some(format!("0{d}")),
        16 => Some(d),
        _ => None,
    }
}

/// Address as typed: lines trimmed and collapsed, blank lines dropped; 1–4 lines, 10–300 chars.
pub fn clean_address(s: &str) -> Option<String> {
    let rows: Vec<String> = s.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
    let out = rows.join("\n");
    ((1..=4).contains(&rows.len()) && (10..=300).contains(&out.chars().count())).then_some(out)
}

#[cfg(test)]
mod contact_tests {
    use super::*;

    #[test]
    fn phone_and_address() {
        assert!(valid_phone("+62 812-7777-4860"));
        assert!(valid_phone("(021) 8949 4376"));
        assert!(!valid_phone("12345"));
        assert!(!valid_phone("call me"));
        assert_eq!(clean_address("  Jl. Patriot  No.1 \n\n Bekasi 17145 ").as_deref(), Some("Jl. Patriot No.1\nBekasi 17145"));
        assert!(clean_address("short").is_none());
        assert!(clean_address("a b c d e f\n2\n3\n4\n5").is_none());
    }
}

/// Password rule for every account: 8–72 characters with an uppercase letter, a lowercase letter and a digit
/// (a symbol is recommended, not required).
pub fn password_problem(p: &str) -> Option<&'static str> {
    let ok = p.chars().count() >= 8 && p.len() <= 72 && p.chars().any(|c| c.is_uppercase()) && p.chars().any(|c| c.is_lowercase()) && p.chars().any(|c| c.is_ascii_digit());
    (!ok).then_some("Password must be at least 8 characters with an uppercase letter, a lowercase letter and a number.")
}

#[cfg(test)]
mod password_tests {
    #[test]
    fn rule() {
        assert!(super::password_problem("Abcdef12").is_none());
        assert!(super::password_problem("abcdef12").is_some());
        assert!(super::password_problem("ABCDEF12").is_some());
        assert!(super::password_problem("Abcdefgh").is_some());
        assert!(super::password_problem("Ab1").is_some());
    }
}
