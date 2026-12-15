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
        None => s.to_string(),
    }
}

pub fn tr(s: &str) -> String {
    tr_in(current(), s)
}

/// Language for a request: the signed-in user's preference, else the cookie, else Indonesian.
pub fn resolve(headers: &HeaderMap, user_lang: Option<&str>) -> &'static str {
    let pick = user_lang.map(str::to_string).or_else(|| crate::auth::cookie(headers, LANG_COOKIE));
    if pick.as_deref() == Some("en") { "en" } else { "id" }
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
    fn every_translation_is_non_empty() {
        for (k, v) in dict() {
            assert!(!v.trim().is_empty(), "empty translation for {k:?}");
        }
    }
}
