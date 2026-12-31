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

/// Content rules for registration fields (mirrored in static/wz-auth.js). Empty values are left to the
/// "required" checks. They catch obvious nonsense; they cannot prove that data is real.
pub fn field_problem(field: &str, value: &str) -> Option<&'static str> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    let letters = v.chars().filter(|c| c.is_alphabetic()).count();
    let digits: String = v.chars().filter(char::is_ascii_digit).collect();
    let bad = |ok: bool, msg: &'static str| (!ok).then_some(msg);
    match field {
        "director_name" | "full_name" | "billing_name" | "admin_name" | "legal_name" | "tech_name" | "akta_pendirian_notary" | "akta_perubahan_notary" | "director_birth_place" | "city" | "province" => {
            bad(letters >= 3 && v.chars().all(|c| c.is_alphabetic() || " .,'’-()".contains(c)), "Use letters, not numbers.")
        }
        "company_name" | "company_group" | "business_type" | "director_position" | "billing_position" | "admin_position" | "legal_position" | "tech_position" => bad(letters >= 2, "Write it in words, not only numbers."),
        "director_ktp_address" | "address" | "billing_address" => bad(v.chars().count() >= 10 && letters >= 5 && v.split_whitespace().count() >= 2, "Enter the full address (street, number, city)."),
        "director_ktp_number" | "ktp_number" => {
            let nik = v.len() == 16 && digits.len() == 16;
            let passport = (6..=9).contains(&v.len()) && v.chars().all(|c| c.is_ascii_alphanumeric()) && letters >= 1 && digits.len() >= 5;
            bad(nik || passport, "NIK must be 16 digits, or enter a valid passport number.")
        }
        // Mobile: Indonesian numbers start with 8 (after +62 or 0); other countries are written with "+".
        "director_phone" | "billing_phone" | "admin_phone" | "legal_phone" | "tech_phone" | "phone" => {
            let ok = if v.starts_with('+') && !v.starts_with("+62") {
                (8..=15).contains(&digits.len())
            } else {
                let d = if v.starts_with("+62") { &digits[2..] } else { digits.as_str() }.trim_start_matches('0');
                d.starts_with('8') && (9..=12).contains(&d.len())
            };
            bad(ok && valid_phone(v), "Mobile numbers start with 8 and have 9 to 12 digits.")
        }
        "postal_code" => bad(v.len() == 5 && digits.len() == 5, "Postal code must be 5 digits."),
        "website" => {
            let host = v.strip_prefix("https://").or_else(|| v.strip_prefix("http://")).and_then(|r| r.split(['/', '?', ':']).next());
            let ok = host.is_some_and(|h| h.contains('.') && !v.contains(char::is_whitespace) && h.split('.').all(|p| !p.is_empty()) && h.rsplit('.').next().is_some_and(|t| t.len() >= 2 && t.chars().all(char::is_alphabetic)));
            bad(ok, "Write the full address, for example https://www.example.com.")
        }
        "nib_number" => bad(digits.len() == 13 && v.len() == 13, "NIB must be 13 digits."),
        _ => None,
    }
}

/// `field_problem` for forms inside the portal: the message starts with the field label, already translated.
pub fn check_field(label: &str, field: &str, value: &str) -> Result<(), String> {
    match field_problem(field, value) {
        Some(m) => Err(format!("{}: {}", crate::i18n::tr(label), crate::i18n::tr(m))),
        None => Ok(()),
    }
}

/// Stored form of a phone number: "+62 812-7777-4860". Numbers already written with "+" are kept.
pub fn intl_phone(s: &str) -> String {
    let s = s.trim();
    if s.is_empty() || s.starts_with('+') {
        return s.to_string();
    }
    format!("+62 {}", s.trim_start_matches('0'))
}

/// Nomor telepon seperti di isian (static/wz-file.js): "0812..." → "+62 812-0000-0012". Nomor luar negeri dibiarkan.
pub fn pretty_phone(s: &str) -> String {
    let s = s.trim();
    let mut d: String = s.chars().filter(char::is_ascii_digit).collect();
    if d.is_empty() || (s.starts_with('+') && !d.starts_with("62")) {
        return s.to_string();
    }
    if d.starts_with("62") {
        d.drain(..2);
    }
    let d = d.trim_start_matches('0');
    let first = if d.starts_with('8') || !["21", "22", "24", "31", "61"].iter().any(|a| d.starts_with(a)) { 3 } else { 2 };
    let groups: Vec<&str> = [(0, first), (first, first + 4), (first + 4, d.len())].iter().filter(|(a, _)| *a < d.len()).map(|(a, b)| &d[*a..(*b).min(d.len())]).collect();
    format!("+62 {}", groups.join("-"))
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
        assert_eq!(super::pretty_phone("081200000012"), "+62 812-0000-0012");
        assert_eq!(super::pretty_phone("+62 812-0000-0012"), "+62 812-0000-0012");
        assert_eq!(super::pretty_phone("02189494376"), "+62 21-8949-4376");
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

#[cfg(test)]
mod field_tests {
    use super::field_problem as p;
    #[test]
    fn rejects_nonsense_and_keeps_real_values() {
        for (k, v) in [("director_name", "123123dsdf"), ("city", "345345"), ("director_ktp_address", "sdfsdfsfsdfsdf"), ("address", "34534535354353453"), ("director_ktp_number", "123213123"), ("director_phone", "345-3534-5"), ("website", "http:/1212234.com"), ("business_type", "345345353"), ("postal_code", "1234")] {
            assert!(p(k, v).is_some(), "{k} {v}");
        }
        for (k, v) in [("director_name", "Budi Santoso, S.H."), ("city", "Jakarta Selatan"), ("address", "Jl. Contoh No. 1, Jakarta"), ("director_ktp_number", "3172010101900001"), ("director_ktp_number", "A1234567"), ("director_phone", "812-7777-2222"), ("phone", "+62 0812 7777 2222"), ("phone", "+65 9123 4567"), ("website", "https://www.example.co.id/a"), ("postal_code", "14240"), ("company_name", "PT 3M Indonesia")] {
            assert!(p(k, v).is_none(), "{k} {v}");
        }
    }
}
