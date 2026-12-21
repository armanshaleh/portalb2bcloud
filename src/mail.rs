//! Optional SMTP delivery (password reset). Without SMTP the link is logged for the operator
//! and staff can still set passwords directly from Users.

use crate::config::SmtpConfig;
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::message::Mailbox;
use lettre::{Address, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

/// Parses an address such as `Wise Zone <noreply@example.com>` or `noreply@example.com`.
/// Lenient about the display name (commas, parentheses, quotes, stray spaces), strict about the address.
pub fn parse_mailbox(raw: &str) -> anyhow::Result<Mailbox> {
    let raw = raw.trim();
    if let Ok(m) = raw.parse::<Mailbox>() {
        return Ok(m);
    }
    let (name, addr) = match (raw.rfind('<'), raw.rfind('>')) {
        (Some(l), Some(r)) if l < r => (raw[..l].trim(), raw[l + 1..r].trim()),
        _ => ("", raw),
    };
    let name = name.trim_matches(|c| c == '"' || c == '\'' || c == ' ').trim();
    let addr: Address = addr
        .trim_matches(|c| c == '"' || c == '\'')
        .parse()
        .map_err(|e| anyhow::anyhow!("{raw:?} is not a valid email address ({e})"))?;
    Ok(Mailbox::new((!name.is_empty()).then(|| name.to_string()), addr))
}

/// Sends one email with an optional Reply-To address and one attachment `(file name, bytes, MIME type)`.
/// Returns `Ok(false)` when no SMTP server is given.
pub async fn send_with(
    smtp: Option<&SmtpConfig>,
    to: &str,
    subject: &str,
    body: String,
    reply_to: Option<&str>,
    attachment: Option<(String, Vec<u8>, &str)>,
) -> anyhow::Result<bool> {
    let Some(cfg) = smtp else {
        tracing::warn!(%to, %subject, "SMTP not configured; email not sent");
        return Ok(false);
    };
    let mut builder = Message::builder()
        .from(parse_mailbox(&cfg.from).map_err(|e| anyhow::anyhow!("invalid SMTP_FROM: {e}"))?)
        .to(parse_mailbox(to).map_err(|e| anyhow::anyhow!("invalid recipient: {e}"))?)
        .subject(subject);
    if let Some(r) = reply_to.and_then(|r| parse_mailbox(r).ok()) {
        builder = builder.reply_to(r);
    }
    // Teks biasa + versi HTML berdesain kanvas Wise Zone (logo Wise Zone, footer 3 kantor).
    let html = html_email(&body, &cfg.from);
    let alt = lettre::message::MultiPart::alternative_plain_html(body, html);
    let msg = match attachment {
        None => builder.multipart(alt)?,
        Some((name, bytes, mime)) => builder.multipart(
            lettre::message::MultiPart::mixed()
                .multipart(alt)
                .singlepart(lettre::message::Attachment::new(name).body(bytes, ContentType::parse(mime)?)),
        )?,
    };
    let builder = match cfg.security.as_str() {
        "tls" => AsyncSmtpTransport::<Tokio1Executor>::relay(&cfg.host)?,
        "none" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&cfg.host),
        _ => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&cfg.host)?,
    };
    let mut builder = builder.port(cfg.port);
    // Log in only with both a username and a password (local relays accept mail without authentication).
    if !cfg.username.is_empty() && !cfg.password.is_empty() {
        builder = builder.credentials(Credentials::new(cfg.username.clone(), cfg.password.clone()));
    }
    builder
        .build()
        .send(msg)
        .await
        .map_err(|e| anyhow::anyhow!("SMTP {}:{} ({}): {e}", cfg.host, cfg.port, cfg.security))?;
    Ok(true)
}

/// One outgoing email. `mailbox: None` = a system email (no-reply).
pub struct Outgoing<'a> {
    pub mailbox: Option<crate::settings::Mailbox>,
    pub to: &'a str,
    pub subject: &'a str,
    pub body: String,
    pub reply_to: Option<&'a str>,
    pub attachment: Option<(String, Vec<u8>, &'a str)>,
    /// Who caused the email (for the audit log); `None` = the system.
    pub actor: Option<(uuid::Uuid, &'a str)>,
    /// Queue order, lower first: 1 password reset, 2 invitation, 3 business documents, 9 notifications.
    pub priority: i16,
}

/// Queues an email. The background sender delivers it through the mailbox's own SMTP account (else no-reply),
/// at most one per account every N seconds, and records the result in the audit log. Returns `Ok(true)` once queued.
pub async fn deliver(state: &crate::state::AppState, m: Outgoing<'_>) -> anyhow::Result<bool> {
    let (name, bytes, mime) = match m.attachment {
        Some((n, b, t)) => (Some(n), Some(b), Some(t.to_string())),
        None => (None, None, None),
    };
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO email_outbox (mailbox, to_addr, subject, body, reply_to, attachment_name, attachment_mime, attachment, actor_id, actor_email, priority)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) RETURNING id",
    )
    .bind(m.mailbox.map(|b| b.key()))
    .bind(m.to)
    .bind(m.subject)
    .bind(&m.body)
    .bind(m.reply_to)
    .bind(&name)
    .bind(&mime)
    .bind(&bytes)
    .bind(m.actor.map(|a| a.0))
    .bind(m.actor.map(|a| a.1))
    .bind(m.priority)
    .fetch_one(&state.db)
    .await?;
    let details = serde_json::json!({ "to": m.to, "subject": m.subject, "via": m.mailbox.map(|b| b.key()).unwrap_or("no-reply"), "attachment": name, "error": null });
    if let Err(e) = crate::util::audit(&state.db, m.actor.map(|a| a.0), m.actor.map(|a| a.1), "email.queued", "email", Some(id), Some(details)).await {
        tracing::error!(error = %e, "could not write the email audit entry");
    }
    Ok(true)
}

/// Sends immediately (test buttons), bypassing the queue, and audits the result.
pub async fn send_now(state: &crate::state::AppState, smtp: Option<&SmtpConfig>, via: &str, to: &str, subject: &str, body: String, actor: (uuid::Uuid, &str)) -> anyhow::Result<bool> {
    let result = send_with(smtp, to, subject, body, None, None).await;
    let (action, error) = match &result {
        Ok(true) => ("email.sent", None),
        Ok(false) => ("email.failed", Some("SMTP not configured".to_string())),
        Err(e) => ("email.failed", Some(e.to_string())),
    };
    let details = serde_json::json!({ "to": to, "subject": subject, "via": via, "attachment": null, "error": error });
    if let Err(e) = crate::util::audit(&state.db, Some(actor.0), Some(actor.1), action, "email", None, Some(details)).await {
        tracing::error!(error = %e, "could not write the email audit entry");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::parse_mailbox;

    #[test]
    fn lenient_from_addresses() {
        for (raw, want) in [
            ("Wise Zone <noreply@wise.net.id>", "noreply@wise.net.id"),
            ("\"Wise Zone <noreply@wise.net.id>\"", "noreply@wise.net.id"),
            ("Wise Zone, Artawise <a@b.id>", "a@b.id"),
            ("Wise Zone (Artawise) <a@b.id>", "a@b.id"),
            ("Wise Zone < a@b.id >", "a@b.id"),
            ("noreply@wise.net.id", "noreply@wise.net.id"),
        ] {
            let m = parse_mailbox(raw).unwrap_or_else(|e| panic!("{raw}: {e}"));
            assert_eq!(m.email.to_string(), want, "{raw}");
        }
        assert!(parse_mailbox("Wise Zone").is_err());
        assert!(parse_mailbox("Wise Zone <not-an-email>").is_err());
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// HTML email in the Wise Zone card style (template "Template Email" on the design canvas):
/// Wise Zone logo, the message as paragraphs, and a footer with the three offices in columns.
pub fn html_email(body: &str, from: &str) -> String {
    let base = std::env::var("APP_URL").unwrap_or_default().trim_end_matches('/').to_string();
    let sender = from.rsplit('<').next().unwrap_or(from).trim_end_matches('>').trim().to_string();
    let paras: String = body
        .split("\n\n")
        .filter(|p| !p.trim().is_empty())
        .map(|p| {
            let p = esc(p.trim());
            let p = p.split('\n').collect::<Vec<_>>().join("<br>");
            let p = linkify(&p);
            format!(r#"<p style="margin:0 0 12px">{p}</p>"#)
        })
        .collect();
    let col = |title: &str, lines: [&str; 3], first: bool| {
        let border = if first { "" } else { "border-left:1px solid #c9cfdc;" };
        format!(
            r#"<td valign="top" style="{border}padding:0 10px;font-size:10px;line-height:15px;color:#5a6480;white-space:nowrap"><b style="display:block;color:#1b2552;font-size:11.5px">{title}</b>{}<br>{}<br>{}</td>"#,
            lines[0], lines[1], lines[2]
        )
    };
    let offices = format!(
        "{}{}{}",
        col("Head Office", ["Jl. Patriot, RT.001/RW.003", "Jakasampurna, Kec. Bekasi Barat", "Kota Bekasi, Jawa Barat 17145"], true),
        col("Registered Office", ["Jl. Gading Kirana Tim. No.A-11/15", "Kel. Kelapa Gading Barat", "Jakarta Utara, DKI Jakarta 14240"], false),
        col("NOC", ["Jl. Al-Ikhlas No.4, RT.010/RW.005", "Jakasampurna, Kec. Bekasi Barat", "Kota Bekasi, Jawa Barat 17145"], false),
    );
    let noreply = if sender.starts_with("no-reply") { ". Mohon jangan membalas email ini" } else { "" };
    format!(
        r#"<!doctype html><html><body style="margin:0;background:#eef2f8;font-family:Arial,Helvetica,sans-serif;color:#1b2552">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="background:#eef2f8;padding:28px 0"><tr><td align="center">
<table role="presentation" width="600" cellpadding="0" cellspacing="0" style="max-width:600px;width:100%;background:#fff;border:1px solid #d7dbe6;border-radius:12px;overflow:hidden">
<tr><td style="padding:18px 28px;border-bottom:1px solid #e3e7ef"><img src="{base}/static/brand/wisezone-light.png" alt="Wise Zone" height="34" style="display:block;height:34px;width:auto"></td></tr>
<tr><td style="padding:26px 28px 14px;font-size:14px;line-height:22px;color:#2a3352">{paras}</td></tr>
<tr><td style="background:#f6f8fb;border-top:1px solid #e3e7ef;padding:16px 28px">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="border-bottom:1px solid #e3e7ef;padding-bottom:12px;margin-bottom:10px"><tr>{offices}</tr></table>
<p style="margin:10px 0 0;text-align:center;font-size:11px;line-height:17px;color:#5a6480"><b style="color:#1b2552">PT Arta Teletama Teknologi</b> · wise.net.id · +62 21-89494376<br>Email ini dikirim dari {sender}{noreply}.</p>
</td></tr></table></td></tr></table></body></html>"#,
        sender = esc(&sender)
    )
}

/// Turns bare https:// addresses (already escaped) into links.
fn linkify(s: &str) -> String {
    let mut out = String::new();
    for (i, word) in s.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        if word.starts_with("https://") || word.starts_with("http://") {
            out.push_str(&format!(r#"<a href="{word}" style="color:#1a6fbf;font-weight:700">{word}</a>"#));
        } else {
            out.push_str(word);
        }
    }
    out
}
