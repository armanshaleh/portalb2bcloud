//! One-shot toast messages carried across a redirect in a short-lived cookie.

use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};

pub const COOKIE: &str = "wc_flash";

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn cookie_value(kind: &str, msg: &str) -> String {
    let msg: String = msg.chars().take(300).collect();
    format!("{COOKIE}={}; Path=/; Max-Age=60; HttpOnly; SameSite=Lax", encode(&format!("{kind}|{msg}")))
}

pub fn clear_cookie() -> &'static str {
    "wc_flash=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax"
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Flash {
    pub kind: String,
    pub msg: String,
    /// "Urungkan": POST target of the undo action and its form fields (set only by server code).
    pub undo_action: Option<String>,
    pub undo_fields: Vec<(String, String)>,
}

pub fn read(headers: &HeaderMap) -> Option<Flash> {
    let raw = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .map(str::trim)
        .find_map(|c| c.strip_prefix("wc_flash="))?;
    if raw.is_empty() {
        return None;
    }
    let decoded = decode(raw);
    let (kind, msg) = decoded.split_once('|')?;
    if kind == "undo" {
        // undo|<path>?<k=v&…>|<message>
        let (undo, msg) = msg.split_once('|')?;
        let (path, query) = undo.split_once('?').unwrap_or((undo, ""));
        if !path.starts_with("/backend/") {
            return Some(Flash { kind: "success".into(), msg: msg.to_string(), undo_action: None, undo_fields: Vec::new() });
        }
        let fields = query.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        return Some(Flash { kind: "success".into(), msg: msg.to_string(), undo_action: Some(path.to_string()), undo_fields: fields });
    }
    Some(Flash { kind: if kind == "error" { "error".into() } else { "success".into() }, msg: msg.to_string(), undo_action: None, undo_fields: Vec::new() })
}

/// 303 redirect that shows a success toast on the next page.
pub fn redirect_ok(to: &str, msg: &str) -> Response {
    let mut res = (StatusCode::SEE_OTHER, [(header::LOCATION, to.to_string())]).into_response();
    if let Ok(v) = HeaderValue::from_str(&cookie_value("success", msg)) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res
}

/// Success toast with an "Urungkan" (undo) button that POSTs `undo` (`/backend/…?field=value&…`).
pub fn redirect_ok_undo(to: &str, msg: &str, undo: &str) -> Response {
    let mut res = (StatusCode::SEE_OTHER, [(header::LOCATION, to.to_string())]).into_response();
    let msg: String = msg.chars().take(200).collect();
    let v = format!("{COOKIE}={}; Path=/; Max-Age=60; HttpOnly; SameSite=Lax", encode(&format!("undo|{undo}|{msg}")));
    if let Ok(v) = HeaderValue::from_str(&v) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res
}

pub fn redirect(to: &str) -> Response {
    (StatusCode::SEE_OTHER, [(header::LOCATION, to.to_string())]).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let v = cookie_value("success", "Ticket TCK-2026-00001 opened · ok");
        let raw = v.split(';').next().unwrap().trim_start_matches("wc_flash=");
        assert_eq!(decode(raw), "success|Ticket TCK-2026-00001 opened · ok");
    }
}
