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
