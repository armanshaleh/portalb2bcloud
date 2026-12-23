//! Server-side HTML rendering (minijinja, templates embedded at build time).

use crate::auth::CurrentUser;
use crate::error::AppResult;
use crate::flash;
use crate::state::AppState;
use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::{Html, IntoResponse, Response};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use minijinja::value::Value;
use minijinja::{context, Environment};
use serde::Serialize;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded.rs"));
}
pub use embedded::STATIC;

pub const BRAND_NAME: &str = "Wise Zone";
pub const BRAND_LEGAL: &str = "PT Arta Teletama Teknologi";
pub const BRAND_TAGLINE: &str = "Leading the Future";

/// Short fingerprint of the embedded static files, appended to asset URLs so browsers
/// pick up a new stylesheet or script right after a deploy.
pub fn asset_version() -> &'static str {
    use std::sync::OnceLock;
    static V: OnceLock<String> = OnceLock::new();
    V.get_or_init(|| {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for (name, bytes) in STATIC.iter() {
            for b in name.as_bytes().iter().chain(bytes.iter()) {
                h ^= u64::from(*b);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
        }
        format!("{:08x}", h as u32)
    })
}

/// Inline SVG icon from the sprite (`static/icons.svg`); decorative, hidden from screen readers.
pub fn icon_markup(name: &str) -> String {
    let safe: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    format!(r#"<svg class="i" aria-hidden="true" focusable="false"><use href="/static/icons.svg?v={}#{safe}"></use></svg>"#, asset_version())
}

/// Status codes such as `PENDING_APPROVAL` read better as "Pending approval" in badges and tables.
/// Short all-caps words (acronyms like PPN, IP, DC) are left alone.
pub fn sentence_case(s: &str) -> String {
    let letters: Vec<char> = s.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() <= 4 || letters.iter().any(|c| c.is_lowercase()) {
        return s.to_string();
    }
    const ACRONYMS: &[&str] = &[
        "KTP", "NPWP", "NIB", "PIC", "SK", "IP", "DC", "PPN", "DPP", "PPH", "PO", "QUO", "INV", "FMO", "REC", "ENT", "IND", "OTC",
        "MRC", "BA", "BAA", "BAST", "SPK", "SPH", "FAB", "PKS", "VLAN", "SLA", "NDA", "MSA", "NOC", "PDF", "CSV", "PKP", "AHU",
    ];
    let mut out = String::with_capacity(s.len());
    for (i, word) in s.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let bare: String = word.chars().filter(|c| c.is_alphanumeric()).collect();
        if ACRONYMS.contains(&bare.as_str()) {
            out.push_str(word);
        } else if i == 0 {
            let lower = word.to_lowercase();
            let mut c = lower.chars();
            if let Some(f) = c.next() {
                out.extend(f.to_uppercase());
                out.push_str(c.as_str());
            }
        } else {
            out.push_str(&word.to_lowercase());
        }
    }
    out
}

const STATUS_WORDS: &[&str] = &[
    "VERIFIED", "REJECTED", "SUSPENDED", "PENDING", "OPEN", "IN_PROGRESS", "WAITING_CUSTOMER", "RESOLVED", "CLOSED", "ACTIVE", "INACTIVE",
    "PAID", "UNPAID", "OVERDUE", "DRAFT", "APPROVED", "SENT", "CANCELLED", "COMPLETED", "PENDING_APPROVAL", "NEEDS_REVISION", "FAILED", "QUEUED",
];

/// Like [`status_words`], with the status words in `lang` ("is now ACTIVE" → "kini Aktif"), for text built outside a template.
pub fn status_words_in(lang: &str, s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut word = String::new();
    let flush = |w: &mut String, out: &mut String| {
        if STATUS_WORDS.contains(&w.as_str()) {
            out.push_str(&crate::i18n::tr_in(lang, &title_words(&w.replace('_', " ").to_lowercase())));
        } else {
            out.push_str(w);
        }
        w.clear();
    };
    for c in s.chars() {
        if c.is_ascii_uppercase() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Turns status codes inside a sentence ("is now VERIFIED") into words ("is now Verified").
pub fn status_words(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut word = String::new();
    let flush = |w: &mut String, out: &mut String| {
        if STATUS_WORDS.contains(&w.as_str()) {
            out.push_str(&title_words(&w.replace('_', " ").to_lowercase()));
        } else {
            out.push_str(w);
        }
        w.clear();
    };
    for c in s.chars() {
        if c.is_ascii_uppercase() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Title Case for short headings such as notification titles: lowercase words get a capital first letter
/// (small joining words stay lowercase unless first); codes, numbers and words with capitals are left as they are.
pub fn title_words(s: &str) -> String {
    const SMALL: &[&str] = &["a", "an", "and", "or", "of", "on", "in", "to", "for", "by", "via", "the", "at", "dan", "di", "ke", "dari", "untuk", "yang", "atau"];
    let s = status_words(s);
    s.split(' ')
        .enumerate()
        .map(|(i, w)| {
            let lower = w.chars().all(|c| !c.is_alphabetic() || c.is_lowercase()) && w.chars().next().is_some_and(|c| c.is_alphabetic());
            if !lower || (i > 0 && SMALL.contains(&w)) {
                return w.to_string();
            }
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Audit actions ("customer.verify", "STAFF_CREATED") as readable labels ("Customer Verified", "Staff Created").
pub fn action_label(s: &str) -> String {
    const PAST: &[(&str, &str)] = &[
        ("verify", "verified"), ("approve", "approved"), ("reject", "rejected"), ("submit", "submitted"), ("send", "sent"), ("pay", "paid"),
        ("receive", "received"), ("confirm", "confirmed"), ("invoice", "invoiced"), ("create", "created"), ("update", "updated"), ("delete", "deleted"),
        ("revoke", "revoked"), ("archive", "archived"), ("restore", "restored"), ("enable", "enabled"), ("disable", "disabled"), ("publish", "published"),
        ("unpublish", "unpublished"), ("login", "signed in"), ("logout", "signed out"), ("reset", "reset"), ("upload", "uploaded"), ("sign", "signed"),
        ("cancel", "cancelled"), ("close", "closed"), ("reopen", "reopened"), ("assign", "assigned"), ("toggle", "toggled"), ("export", "exported"),
    ];
    let mut words: Vec<String> = s.split(['.', '_', ' ']).filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect();
    if let Some(last) = words.last_mut() {
        if let Some((_, p)) = PAST.iter().find(|(b, _)| b == last) {
            *last = p.to_string();
        }
    }
    if words.len() == 2 && words[0] == "export" {
        words.swap(0, 1);
        words[1] = "exported".into();
    }
    title_words(&words.join(" "))
}

/// Audit action as "object + what happened" in the reader's language ("doc.submitted" → "Dokumen diajukan").
pub fn audit_label(action: &str, lang: &str) -> String {
    const NOUNS: &[(&str, &str, &str)] = &[
        ("account", "Account", "Akun"), ("announcement", "Announcement", "Pengumuman"), ("attachment", "Attachment", "Lampiran"), ("billing", "Billing", "Tagihan"),
        ("category", "Category", "Kategori"), ("contacts", "Contacts", "Kontak"), ("contract", "Contract", "Kontrak"), ("customer", "Customer", "Pelanggan"),
        ("demo", "Demo data", "Data demo"), ("doc", "Document", "Dokumen"), ("document", "Verification file", "Berkas verifikasi"), ("email", "Email", "Email"),
        ("export", "Export", "Ekspor"), ("inquiry", "Service inquiry", "Permintaan layanan"), ("invitation", "Invitation", "Undangan"), ("lifecycle", "Payment reminder", "Pengingat tagihan"),
        ("monitor", "Monitor", "Monitor"), ("noc", "NOC task", "Tugas NOC"), ("order", "Order", "Pesanan"), ("po", "Purchase order", "Pesanan pembelian"),
        ("preorder", "Pre-order", "Pra-pesanan"), ("price", "Customer price", "Harga khusus"), ("product", "Product", "Produk"), ("prospect", "Prospect", "Prospek"),
        ("quotation", "Quotation", "Penawaran"), ("sales", "Sales follow-up", "Tindak lanjut penjualan"), ("service", "Service", "Layanan"), ("settings", "Settings", "Pengaturan"),
        ("spk", "Work order", "SPK"), ("ticket", "Ticket", "Tiket"), ("vendor", "Vendor", "Vendor"), ("password", "Password", "Kata sandi"),
        ("staff", "Staff", "Staf"), ("superuser", "Administrator", "Administrator"),
    ];
    const VERBS: &[(&str, &str, &str)] = &[
        ("created", "created", "dibuat"), ("create", "created", "dibuat"), ("insert", "created", "dibuat"), ("updated", "updated", "diperbarui"), ("update", "updated", "diperbarui"),
        ("saved", "saved", "disimpan"), ("set", "set", "disetel"), ("deleted", "deleted", "dihapus"), ("delete", "deleted", "dihapus"), ("removed", "removed", "dihapus"),
        ("submitted", "submitted", "diajukan"), ("approved", "approved", "disetujui"), ("approve", "approved", "disetujui"), ("rejected", "rejected", "ditolak"), ("reject", "rejected", "ditolak"),
        ("returned", "returned", "dikembalikan"), ("signed", "signed", "ditandatangani"), ("cancelled", "cancelled", "dibatalkan"), ("cancel", "cancelled", "dibatalkan"),
        ("sent", "sent", "dikirim"), ("send", "sent", "dikirim"), ("queued", "queued", "masuk antrean"), ("failed", "failed", "gagal"), ("retry", "retried", "dicoba ulang"),
        ("verify", "verified", "diverifikasi"), ("verified", "verified", "diverifikasi"), ("registered", "registered", "terdaftar"), ("accepted", "accepted", "disetujui pelanggan"),
        ("revoked", "revoked", "dicabut"), ("restored", "restored", "dipulihkan"), ("archived", "archived", "diarsipkan"), ("enabled", "enabled", "diaktifkan"), ("disabled", "disabled", "dinonaktifkan"),
        ("changed", "changed", "diubah"), ("change", "changed", "diubah"), ("reset", "reset", "diatur ulang"), ("toggled", "switched on/off", "diaktifkan/nonaktifkan"),
        ("uploaded", "uploaded", "diunggah"), ("upload", "file uploaded", "berkas diunggah"), ("report", "report added", "laporan ditambahkan"), ("revise", "revised", "direvisi"),
        ("seeded", "added", "ditambahkan"), ("activate", "activated", "diaktifkan"), ("start", "started", "dimulai"), ("arrive", "arrived on site", "tiba di lokasi"), ("done", "completed", "selesai"),
        ("paid", "marked paid", "ditandai lunas"), ("penalty", "penalty invoiced", "denda ditagihkan"), ("access", "access updated", "akses diperbarui"), ("reupload", "asked to upload again", "diminta unggah ulang"),
    ];
    let lower = action.to_lowercase();
    let (head, tail) = lower.split_once(['.', '_']).unwrap_or((lower.as_str(), ""));
    let id = lang != "en";
    let pick = |t: &[(&str, &str, &str)], k: &str| t.iter().find(|x| x.0 == k).map(|x| if id { x.2 } else { x.1 }.to_string());
    let Some(noun) = pick(NOUNS, head) else { return action_label(action) };
    if head == "lifecycle" {
        return format!("{noun} ({})", tail.replace('_', " "));
    }
    let last = tail.rsplit(['.', '_']).next().unwrap_or("");
    let verb = pick(VERBS, last).unwrap_or_else(|| last.to_string());
    let detail = tail.strip_suffix(last).unwrap_or("").trim_end_matches(['.', '_']).replace('_', " ");
    if detail.is_empty() { format!("{noun} {verb}") } else { format!("{noun} {verb} ({detail})") }
}

/// Every status bubble reads in Title Case ("Pending approval", "recurring", "OPEN" → "Pending Approval", "Recurring",
/// "Open"), whichever template drew it. Only plain-text bubbles are touched; codes such as "MSA" or "PKP" stay as they are.
pub fn badge_case(html: &str) -> String {
    const OPEN: &str = "<span class=\"badge";
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find(OPEN) {
        let Some(gt) = rest[i..].find('>') else { break };
        let text_start = i + gt + 1;
        out.push_str(&rest[..text_start]);
        rest = &rest[text_start..];
        let end = rest.find('<').unwrap_or(rest.len());
        let text = &rest[..end];
        if rest[end..].starts_with("</span>") && !text.trim().is_empty() {
            out.push_str(&title_words(text));
        } else {
            out.push_str(text);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

pub fn format_idr(n: i64) -> String {
    let neg = n < 0;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    format!("{}Rp {out}", if neg { "-" } else { "" })
}

fn parse_ts(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Utc))
}

pub fn build_env(tz_offset_hours: i32) -> Environment<'static> {
    let mut env = Environment::new();
    for (name, src) in embedded::TEMPLATES {
        env.add_template(name, src).expect("template parses");
    }
    let tz = FixedOffset::east_opt(tz_offset_hours * 3600).unwrap_or(FixedOffset::east_opt(7 * 3600).unwrap());

    env.add_filter("truncate", |s: String, n: Option<usize>| -> String {
        let n = n.unwrap_or(80);
        if s.chars().count() <= n { s } else { format!("{}…", s.chars().take(n).collect::<String>().trim_end()) }
    });
    env.add_filter("idr", |v: Value| -> String {
        let n = v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()).map(|f| f.round() as i64)).unwrap_or(0);
        format_idr(n)
    });
    fn fmt_date(y: i32, m: u32, d: u32) -> String {
        format!("{d:02} {} {y}", crate::i18n::month_short(m as usize - 1))
    }
    env.add_filter("date", move |v: Value| -> String {
        use chrono::Datelike;
        let Some(s) = v.as_str() else { return "—".into() };
        if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
            return fmt_date(d.year(), d.month(), d.day());
        }
        parse_ts(s).map(|d| d.with_timezone(&tz)).map(|d| fmt_date(d.year(), d.month(), d.day())).unwrap_or_else(|| "—".into())
    });
    env.add_filter("datetime", move |v: Value| -> String {
        use chrono::{Datelike, Timelike};
        v.as_str()
            .and_then(parse_ts)
            .map(|d| d.with_timezone(&tz))
            .map(|d| format!("{} {:02}:{:02}", fmt_date(d.year(), d.month(), d.day()), d.hour(), d.minute()))
            .unwrap_or_else(|| "—".into())
    });
    env.add_function("t", |s: String| -> String { crate::i18n::tr(&s) });
    env.add_filter("t", |v: Value| -> String {
        match v.as_str() {
            Some(s) => crate::i18n::tr(s),
            None if v.is_none() || v.is_undefined() => String::new(),
            None => crate::i18n::tr(&v.to_string()),
        }
    });
    env.add_filter("filesize", |v: Value| -> String {
        let b = v.as_i64().unwrap_or(0);
        if b < 1024 {
            format!("{b} B")
        } else if b < 1024 * 1024 {
            format!("{:.0} KB", b as f64 / 1024.0)
        } else {
            format!("{:.1} MB", b as f64 / 1_048_576.0)
        }
    });
    env.add_filter("label", |s: String| -> String { sentence_case(&crate::i18n::tr(&s.replace('_', " "))) });
    env.add_filter("title_words", |s: String| -> String { title_words(&s) });
    env.add_filter("status_words", |s: String| -> String { status_words(&s) });
    env.add_filter("action_label", |s: String| -> String { action_label(&s) });
    env.add_filter("short", |s: String| -> String { s.chars().take(8).collect() });
    env.add_filter("num", |v: Value| -> String {
        match v.as_str() {
            Some(s) => s.trim_end_matches('0').trim_end_matches('.').to_string(),
            None => v.to_string(),
        }
    });
    env.add_filter("ms", |v: Value| -> String {
        if v.is_none() || v.is_undefined() {
            return "—".into();
        }
        f64::try_from(v).map(|f| format!("{f:.0} ms")).unwrap_or_else(|_| "—".into())
    });
    env.add_filter("pct", |v: Value| -> String {
        if v.is_none() || v.is_undefined() {
            return "—".into();
        }
        f64::try_from(v).map(|f| format!("{f:.2}%")).unwrap_or_else(|_| "—".into())
    });
    env.add_filter("pretty_json", |v: Value| -> String {
        serde_json::to_string_pretty(&v).unwrap_or_default()
    });
    env.add_function("icon", |name: String| -> Value { Value::from_safe_string(icon_markup(&name)) });
    // Ikon gaya kanvas (kelas wz-icon) untuk markup .wz-page.
    env.add_function("wi", |name: String| -> Value { Value::from_safe_string(icon_markup(&name).replacen(r#"class="i""#, r#"class="wz-icon""#, 1)) });
    env.add_global("asset_v", asset_version());
    env.add_global("brand_name", BRAND_NAME);
    env.add_global("brand_legal", BRAND_LEGAL);
    env.add_global("brand_tagline", BRAND_TAGLINE);
    env
}

#[cfg(test)]
mod label_tests {
    use super::sentence_case;

    #[test]
    fn status_codes_become_sentence_case() {
        assert_eq!(sentence_case("PENDING APPROVAL"), "Pending approval");
        assert_eq!(sentence_case("MENUNGGU PERSETUJUAN"), "Menunggu persetujuan");
        assert_eq!(sentence_case("PPN"), "PPN");
        assert_eq!(sentence_case("Lunas"), "Lunas");
        assert_eq!(sentence_case("KTP DIRECTOR"), "KTP director");
        assert_eq!(sentence_case("AKTA"), "AKTA");
    }
}

#[derive(Serialize, sqlx::FromRow)]
struct NotificationRow {
    id: uuid::Uuid,
    title: String,
    body: Option<String>,
    link: Option<String>,
    read_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

/// Keys a page never shows (internal ids, credentials) are dropped from the JSON copy of its context.
fn strip_internal(v: &mut serde_json::Value, staff: bool) {
    // Kolom internal disembunyikan dari pelanggan; halaman staf memerlukannya (ID Kuma, jumlah pelanggan).
    const HIDE: [&str; 3] = ["kuma_monitor_id", "customer_count", "customer_user_id"];
    match v {
        serde_json::Value::Object(map) => {
            map.retain(|k, _| {
                let k = k.to_ascii_lowercase();
                !((!staff && HIDE.contains(&k.as_str())) || k.contains("password") || k.contains("secret") || k.contains("token") || k.ends_with("_hash"))
            });
            map.values_mut().for_each(|x| strip_internal(x, staff));
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| strip_internal(x, staff)),
        _ => {}
    }
}

/// Renders a full page with the shared shell context (user, nav, notifications, flash).
pub async fn page(state: &AppState, headers: &HeaderMap, user: Option<&CurrentUser>, template: &str, ctx: Value) -> AppResult<Response> {
    let (notifications, unread) = match user {
        Some(u) => {
            let rows: Vec<NotificationRow> = sqlx::query_as(
                "SELECT id, title, body, link, read_at, created_at FROM notifications WHERE user_id = $1 ORDER BY created_at DESC LIMIT 15",
            )
            .bind(u.id)
            .fetch_all(&state.db)
            .await?;
            let unread: i64 = sqlx::query_scalar("SELECT count(*) FROM notifications WHERE user_id = $1 AND read_at IS NULL")
                .bind(u.id)
                .fetch_one(&state.db)
                .await?;
            (rows, unread)
        }
        None => (vec![], 0),
    };
    let lang = crate::i18n::resolve(headers, user.map(|u| u.language.as_str()));
    crate::i18n::set_current(lang);
    if crate::routes::api_v1::json_page(headers, template) {
        let mut data = serde_json::to_value(&ctx).map_err(anyhow::Error::from)?;
        strip_internal(&mut data, template.starts_with("staff/"));
        return Ok(axum::Json(serde_json::json!({ "page": data, "unread": unread, "lang": lang })).into_response());
    }
    // Tampilan lama portal sudah dihapus: permintaan biasa ke halaman portal dibuka di aplikasi baru.
    if crate::routes::api_v1::app_template(template) {
        let home = if user.is_some_and(|u| u.is_staff) { "/app/backend/dashboard" } else { "/app/user/dashboard" };
        return Ok(axum::response::Redirect::to(home).into_response());
    }
    let fl = flash::read(headers).map(|f| flash::Flash { msg: crate::i18n::tr(&f.msg), ..f });
    let full = context! {
        me => user,
        notifications => notifications,
        unread => unread,
        flash => fl,
        lang => lang,
        ..ctx
    };
    // Pengembangan: DEV_ASSETS_DIR=<repo> memuat template dari disk setiap render (tanpa build ulang).
    let dev_env = std::env::var("DEV_ASSETS_DIR").ok().map(|dir| {
        let mut env = build_env(state.cfg.tz_offset_hours);
        let mut files = Vec::new();
        fn walk(d: &std::path::Path, base: &std::path::Path, out: &mut Vec<(String, String)>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, base, out);
                } else if let Ok(src) = std::fs::read_to_string(&p) {
                    out.push((p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('\\', "/"), src));
                }
            }
        }
        let base = std::path::Path::new(&dir).join("templates");
        walk(&base, &base, &mut files);
        for (name, src) in files {
            let _ = env.add_template_owned(name, src);
        }
        env
    });
    let html = dev_env
        .as_ref()
        .unwrap_or(&state.tpl)
        .get_template(template)
        .and_then(|t| t.render(full))
        .map_err(|e| anyhow::anyhow!("template {template}: {e:#}"))?;
    let mut res = Html(badge_case(&html)).into_response();
    if fl.is_some() {
        res.headers_mut().append(header::SET_COOKIE, HeaderValue::from_static(flash::clear_cookie()));
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idr_format() {
        assert_eq!(format_idr(0), "Rp 0");
        assert_eq!(format_idr(1_320_000), "Rp 1.320.000");
        assert_eq!(format_idr(-5000), "-Rp 5.000");
    }
    #[test]
    fn badges_read_in_title_case() {
        let h = r#"<p>keep me lower</p><span class="badge warning">Pending approval</span><span class="badge info">recurring</span><span class="badge">OPEN</span><span class="badge outline">MSA</span><span class="badge x"><b>x</b> y</span>"#;
        let o = badge_case(h);
        assert!(o.contains(">Pending Approval<") && o.contains(">Recurring<") && o.contains(">Open<") && o.contains(">MSA<"));
        assert!(o.contains("keep me lower") && o.contains("<b>x</b> y"));
    }
    #[test]
    fn json_pages_hide_internal_keys() {
        let mut v = serde_json::json!({"a": 1, "kuma_monitor_id": 3, "rows": [{"password_hash": "x", "name": "n", "reset_token": "t"}]});
        let mut staff = v.clone();
        strip_internal(&mut v, false);
        assert_eq!(v, serde_json::json!({"a": 1, "rows": [{"name": "n"}]}));
        strip_internal(&mut staff, true);
        assert_eq!(staff, serde_json::json!({"a": 1, "kuma_monitor_id": 3, "rows": [{"name": "n"}]}));
    }
    #[test]
    fn all_templates_parse() {
        let _ = build_env(7);
    }
}

/// System pages in the canvas sign-in layout (404, 403, session ended, maintenance, errors).
/// Rendered without request state, so they use a shared environment built once.
pub struct SystemPage<'a> {
    pub icon: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub note: String,
    pub action: Option<(&'a str, &'a str)>,
    pub warning: bool,
}

pub fn system_page(status: axum::http::StatusCode, p: SystemPage) -> Response {
    use std::sync::OnceLock;
    static ENV: OnceLock<Environment<'static>> = OnceLock::new();
    let env = ENV.get_or_init(|| build_env(7));
    let lang = crate::i18n::current();
    let html = env.get_template("auth/system.html").and_then(|t| {
        t.render(context! {
            lang => lang, flash => Option::<flash::Flash>::None, icon => p.icon, title => p.title, body => p.body, note => p.note,
            action_href => p.action.map(|a| a.0), action_label => p.action.map(|a| a.1), warning => p.warning,
        })
    });
    match html {
        Ok(h) => (status, Html(h)).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "system page");
            (status, Html(format!("<!doctype html><title>{0}</title><h1>{0}</h1><p>{1}</p><p><a href=\"/\">Wise Zone</a></p>", crate::i18n::tr(p.title), crate::i18n::tr(p.body)))).into_response()
        }
    }
}
