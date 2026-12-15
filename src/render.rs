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

pub const BRAND_NAME: &str = "Wise Cloud";
pub const BRAND_LEGAL: &str = "PT Arta Teletama Teknologi";
pub const BRAND_TAGLINE: &str = "Built with Trust.";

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
    env.add_filter("label", |s: String| -> String { crate::i18n::tr(&s.replace('_', " ")) });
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
    env.add_global("brand_name", BRAND_NAME);
    env.add_global("brand_legal", BRAND_LEGAL);
    env.add_global("brand_tagline", BRAND_TAGLINE);
    env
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
    let fl = flash::read(headers).map(|f| flash::Flash { msg: crate::i18n::tr(&f.msg), kind: f.kind });
    let full = context! {
        me => user,
        notifications => notifications,
        unread => unread,
        flash => fl,
        lang => lang,
        ..ctx
    };
    let html = state
        .tpl
        .get_template(template)
        .and_then(|t| t.render(full))
        .map_err(|e| anyhow::anyhow!("template {template}: {e:#}"))?;
    let mut res = Html(html).into_response();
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
    fn all_templates_parse() {
        let _ = build_env(7);
    }
}
