//! Indonesian / English interface. Source strings are English; `i18n/id.json` maps them to Indonesian.
//! The active language is set per render (thread-local), so imported template macros translate too.

use axum::http::HeaderMap;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

pub const LANG_COOKIE: &str = "wc_lang";

fn dict() -> &'static HashMap<String, String> {
    static D: OnceLock<HashMap<String, String>> = OnceLock::new();
    D.get_or_init(|| serde_json::from_str(include_str!("../i18n/id.json")).expect("i18n/id.json is valid JSON"))
}

thread_local! {
    static LANG: RefCell<&'static str> = const { RefCell::new("id") };
}

pub fn set_current(lang: &str) {
    LANG.with(|l| *l.borrow_mut() = if lang == "en" { "en" } else { "id" });
}

pub fn current() -> &'static str {
    LANG.with(|l| *l.borrow())
}

/// Translates `s` into `lang`, keeping surrounding whitespace. Unknown strings stay English.
pub fn tr_in(lang: &str, s: &str) -> String {
    if lang != "id" {
        return s.to_string();
    }
    let core = s.trim();
    if core.is_empty() {
        return s.to_string();
    }
    match dict().get(core) {
        Some(t) => {
            let lead = &s[..s.len() - s.trim_start().len()];
            let trail = &s[s.trim_end().len()..];
            format!("{lead}{t}{trail}")
        }
        None => tr_pattern(core).map(|t| s.replacen(core, &t, 1)).unwrap_or_else(|| s.to_string()),
    }
}

/// Kalimat dinamis (mis. "Type {} to confirm termination."): kunci kamus berisi `{}` untuk bagian yang berubah,
/// diisi ulang dengan urutan yang sama di terjemahan.
fn tr_pattern(s: &str) -> Option<String> {
    static P: OnceLock<Vec<(Vec<String>, String)>> = OnceLock::new();
    let pats = P.get_or_init(|| {
        let mut p: Vec<(Vec<String>, String)> = dict().iter().filter(|(k, _)| k.contains("{}")).map(|(k, v)| (k.split("{}").map(str::to_string).collect(), v.clone())).collect();
        // Pola paling spesifik (teks tetapnya paling panjang) menang: "Your account status is now {}." sebelum "{} is now {}.".
        p.sort_by(|a, b| b.0.concat().len().cmp(&a.0.concat().len()).then_with(|| a.0.cmp(&b.0)));
        p
    });
    'next: for (pieces, out) in pats {
        let (first, last) = (&pieces[0], &pieces[pieces.len() - 1]);
        if !s.starts_with(first.as_str()) || !s.ends_with(last.as_str()) || s.len() < first.len() + last.len() {
            continue;
        }
        let mut rest = &s[first.len()..s.len() - last.len()];
        let mut values = Vec::new();
        for mid in &pieces[1..pieces.len() - 1] {
            match rest.find(mid.as_str()) {
                Some(i) if !mid.is_empty() => {
                    values.push(&rest[..i]);
                    rest = &rest[i + mid.len()..];
                }
                _ => continue 'next,
            }
        }
        values.push(rest);
        if values.iter().any(|v| v.is_empty()) {
            continue;
        }
        let mut t = String::new();
        let parts: Vec<&str> = out.split("{}").collect();
        for (i, part) in parts.iter().enumerate() {
            t.push_str(part);
            if i + 1 < parts.len() {
                t.push_str(values.get(i).copied().unwrap_or(""));
            }
        }
        return Some(t);
    }
    None
}

pub fn tr(s: &str) -> String {
    tr_in(current(), s)
}

/// Language for a request: the signed-in user's preference, else the cookie, else English.
pub fn resolve(headers: &HeaderMap, user_lang: Option<&str>) -> &'static str {
    let pick = user_lang.map(str::to_string).or_else(|| crate::auth::cookie(headers, LANG_COOKIE));
    if pick.as_deref() == Some("id") { "id" } else { "en" }
}

pub fn lang_cookie(lang: &str) -> String {
    format!("{LANG_COOKIE}={lang}; Path=/; Max-Age=31536000; SameSite=Lax")
}

const MONTHS_ID: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
const MONTHS_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn month_short(m0: usize) -> &'static str {
    if current() == "id" { MONTHS_ID[m0 % 12] } else { MONTHS_EN[m0 % 12] }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dictionary_loads_and_translates() {
        assert!(dict().len() > 100);
        assert_eq!(tr_in("id", "  Sign in "), format!("  {} ", dict()["Sign in"]));
        assert_eq!(tr_in("en", "Sign in"), "Sign in");
        assert_eq!(tr_in("id", "no such string 123"), "no such string 123");
    }
    #[test]
    fn dynamic_messages_translate() {
        assert_eq!(tr_in("id", "Type SVC-26-00001 to confirm termination."), "Ketik SVC-26-00001 untuk mengonfirmasi penghentian.");
        assert_eq!(tr_in("id", "ADMIN: enter a name, a valid email and a valid phone."), "ADMIN: isi nama, email yang valid, dan telepon yang valid.");
        assert_eq!(tr_in("en", "Ticket T-1 opened."), "Ticket T-1 opened.");
    }

    #[test]
    fn every_translation_is_non_empty() {
        for (k, v) in dict() {
            assert!(!v.trim().is_empty(), "empty translation for {k:?}");
        }
    }
}

#[cfg(test)]
mod notification_text {
    use super::tr_in;

    /// Teks notifikasi dari trigger database harus keluar dalam Bahasa Indonesia penuh.
    #[test]
    fn notifications_are_fully_indonesian() {
        let id = |s: &str| crate::render::status_words_in("id", &tr_in("id", s));
        assert_eq!(id("Your account status is now VERIFIED."), "Status akun Anda kini Terverifikasi.");
        assert_eq!(id("SVC-1 · Cloud is now PENDING ACTIVATION."), "SVC-1 · Cloud kini menunggu aktivasi.");
        assert!(!id("SVC-1 · Cloud is now ACTIVE.").contains("is now"));
    }
}
