//! Optional SMTP delivery (password reset). Without SMTP the link is logged for the operator
//! and staff can still set passwords directly from Users.

use crate::settings::CompanySettings;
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
    company: &CompanySettings,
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
    // Teks biasa + versi HTML berdesain kanvas Wise Zone (logo Wise Zone; footer kantor, situs, dan telepon dari Pengaturan).
    let html = html_email_with(&body, &cfg.from, attachment.as_ref().map(|a| a.0.as_str()), company);
    let alt = lettre::message::MultiPart::alternative_plain_html(plain_text(&body), html);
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
pub async fn deliver(state: &crate::state::AppState, mut m: Outgoing<'_>) -> anyhow::Result<bool> {
    let lang = recipient_lang(&state.db, m.to).await?;
    m.subject = pick(m.subject, &lang);
    m.body = pick(&m.body, &lang).to_string();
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
    let company = CompanySettings::load(&state.db, &state.cfg).await.map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let lang = recipient_lang(&state.db, to).await?;
    let (subject, body) = (pick(subject, &lang), pick(&body, &lang).to_string());
    let result = send_with(smtp, to, subject, body, None, None, &company).await;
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
    use super::{html_email_with, parse_mailbox, plain_text};
    use crate::settings::{CompanySettings, Office};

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

    #[test]
    fn email_markup_renders() {
        let body = "@@ Wise Cloud\n\n# Faktur tagihan terbit\n\nYth. PT A,\n\n| Nomor: INV-1\n| Total: Rp 1\n\n[[Lihat Faktur]] https://x/y\n\n~ Catatan";
        let company: CompanySettings = serde_json::from_str(r#"{"phone":"+62 1","email":"a@b.c","website":"w.id","npwp":"","offices":[],"payment_info":"","payment_info_personal":"","due_cloud":7,"due_network":14,"due_managed":21,"due_merged":7}"#).unwrap();
        let company = CompanySettings { offices: vec![Office { label: "Kantor A".into(), address: "Jl. Satu\nBekasi".into() }], ..company };
        let html = html_email_with(body, "Wise Zone <billing@artawise.com>", Some("INV-1.pdf"), &company);
        assert!(html.contains("Kantor A</b>Jl. Satu<br>Bekasi") && html.contains("w.id · +62 1"));
        assert!(html.contains("Faktur tagihan terbit</h1>") && html.contains("INV-1.pdf") && html.contains(">Lihat Faktur</a>") && html.contains("Wise Cloud</span>"));
        assert_eq!(plain_text(body), "# Faktur tagihan terbit".trim_start_matches("# ").to_string() + "\n\nYth. PT A,\n\nNomor: INV-1\nTotal: Rp 1\n\nLihat Faktur: https://x/y\n\nCatatan");
        // Pratinjau manual: EMAIL_PREVIEW=/tmp/x.html cargo test email_markup_renders
        if let (Ok(path), Ok(src)) = (std::env::var("EMAIL_PREVIEW"), std::env::var("EMAIL_BODY_FILE").and_then(|f| std::fs::read_to_string(f).map_err(|_| std::env::VarError::NotPresent))) {
            let att = std::env::var("EMAIL_ATTACHMENT").ok();
            std::fs::write(path, html_email_with(&src, "Wise Zone <billing@artawise.com>", att.as_deref(), &company)).ok();
        }
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Email body markup (one block per paragraph, blank line between blocks), rendered like the e-* boards on the canvas:
/// `@@ Wise Cloud` badge beside the logo · `# Judul` heading · `| Label: Nilai` rows of the summary box ·
/// `[[Tombol]] https://…` primary button · `~ catatan` small grey note. Anything else is a paragraph.
/// The plain-text part drops the markers (`plain_text`).
pub fn plain_text(body: &str) -> String {
    body.lines()
        .filter(|l| !l.starts_with("@@ "))
        .map(|l| {
            if let Some(t) = l.strip_prefix("# ") {
                t.to_string()
            } else if let Some(t) = l.strip_prefix("| ") {
                t.to_string()
            } else if let Some(t) = l.strip_prefix("~ ") {
                t.to_string()
            } else if let Some(rest) = l.strip_prefix("[[") {
                match rest.split_once("]] ") {
                    Some((label, url)) => format!("{label}: {url}"),
                    None => l.to_string(),
                }
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim_start()
        .to_string()
}

/// Nama lini untuk lencana email.
pub fn line_badge(line: Option<&str>) -> &'static str {
    match line {
        Some("CLOUD") => "Wise Cloud",
        Some("NETWORK") => "Wise Network",
        Some("MANAGED") => "Wise Managed",
        _ => "",
    }
}

/// "22 Des 2026".
pub fn date_id(d: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
    format!("{} {} {}", d.day(), M[d.month0() as usize], d.year())
}

/// "22 Dec 2026".
pub fn date_en(d: chrono::NaiveDate) -> String {
    d.format("%-d %b %Y").to_string()
}

/// One email in two languages: Indonesian on top, a divider, then English.
pub fn bilingual(id: &str, en: &str) -> String {
    format!("{id}{SPLIT}{en}")
}

/// Separates the Indonesian and English version until the recipient's language is known.
const SPLIT: char = '\u{1e}';

/// The one version of a `bilingual` text that the recipient gets.
pub fn pick<'a>(text: &'a str, lang: &str) -> &'a str {
    match text.split_once(SPLIT) {
        Some((id, en)) => if lang == "en" { en.trim() } else { id.trim() },
        None => text,
    }
}

/// Language of the account behind an address (a user, or a customer contact); without an account: Indonesian.
pub async fn recipient_lang(db: &sqlx::PgPool, to: &str) -> anyhow::Result<String> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(
           (SELECT language FROM users WHERE email = lower($1)),
           (SELECT u.language FROM customer_contacts cc JOIN customers c ON c.id = cc.customer_id JOIN users u ON u.id = c.user_id WHERE lower(cc.email) = lower($1) LIMIT 1),
           'id')",
    )
    .bind(to.rsplit('<').next().unwrap_or(to).trim_end_matches('>').trim())
    .fetch_one(db)
    .await?)
}

/// Removes characters that would break the line-based email markup.
pub fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// HTML email in the Wise Zone card style (e-* boards on the design canvas): Wise Zone logo (+ service-line badge),
/// heading, paragraphs, summary box, PDF chip for the attachment, primary button, note, and the offices, website and phone from Settings.
pub fn html_email_with(body: &str, from: &str, attachment: Option<&str>, company: &CompanySettings) -> String {
    let base = std::env::var("APP_URL").unwrap_or_default().trim_end_matches('/').to_string();
    let sender = from.rsplit('<').next().unwrap_or(from).trim_end_matches('>').trim().to_string();
    let mut badge = String::new();
    let mut parts: Vec<String> = Vec::new();
    let attachment = attachment.filter(|a| !a.trim().is_empty());
    let mut chip_done = attachment.is_none();
    let chip = |name: &str| {
        format!(
            r#"<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="border:1px solid #e3e7ef;border-radius:8px;margin:0 0 16px"><tr><td style="padding:9px 12px;font-size:12.5px;color:#1b2552"><span style="display:inline-block;background:#d93a3a;color:#fff;font-size:9.5px;font-weight:700;border-radius:4px;padding:3px 5px;margin-right:8px;vertical-align:middle">PDF</span>{}</td></tr></table>"#,
            esc(name)
        )
    };
    for block in body.split("\n\n").map(str::trim).filter(|b| !b.is_empty()) {
        let lines: Vec<&str> = block.lines().collect();
        if let Some(b) = lines[0].strip_prefix("@@ ") {
            badge = format!(r#"<span style="display:inline-block;background:#e6effa;color:#1a6fbf;font-size:11px;font-weight:700;border-radius:999px;padding:4px 10px">{}</span>"#, esc(b.trim()));
            continue;
        }
        if block == "---" {
            parts.push(r#"<hr style="border:0;border-top:1px solid #d7dbe6;margin:20px 0">"#.to_string());
            continue;
        }
        if let Some(t) = lines[0].strip_prefix("# ") {
            parts.push(format!(r#"<h1 style="margin:0 0 14px;font-size:19px;line-height:26px;color:#1b2552">{}</h1>"#, esc(t.trim())));
            continue;
        }
        if lines.iter().all(|l| l.starts_with("| ")) {
            let rows: String = lines
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let l = &l[2..];
                    let (k, v) = l.split_once(": ").unwrap_or((l, ""));
                    let top = if i == 0 { "" } else { "border-top:1px solid #e3e7ef;" };
                    let mono = if k.starts_with("Nomor") || k.ends_with("Number") { "font-family:Menlo,Consolas,monospace;" } else { "" };
                    format!(
                        r#"<tr><td style="{top}padding:9px 12px;font-size:13px;color:#5a6480">{}</td><td align="right" style="{top}padding:9px 12px;font-size:13px;font-weight:700;color:#1b2552;{mono}">{}</td></tr>"#,
                        esc(k),
                        esc(v)
                    )
                })
                .collect();
            parts.push(format!(r#"<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="border:1px solid #e3e7ef;border-radius:8px;margin:0 0 16px">{rows}</table>"#));
            continue;
        }
        if let Some(rest) = lines[0].strip_prefix("[[") {
            if let Some((label, url)) = rest.split_once("]] ") {
                if !chip_done {
                    parts.push(chip(attachment.unwrap_or_default()));
                    chip_done = true;
                }
                parts.push(format!(
                    r#"<p style="margin:4px 0 16px;text-align:center"><a href="{}" style="display:inline-block;background:#1a6fbf;color:#fff;text-decoration:none;font-weight:700;font-size:13.5px;border-radius:8px;padding:11px 22px">{}</a></p>"#,
                    esc(url.trim()),
                    esc(label)
                ));
                continue;
            }
        }
        if lines[0].starts_with("~ ") {
            let t = lines.iter().map(|l| esc(l.trim_start_matches("~ "))).collect::<Vec<_>>().join("<br>");
            parts.push(format!(r#"<p style="margin:0 0 12px;font-size:12px;line-height:18px;color:#5a6480">{}</p>"#, linkify(&t)));
            continue;
        }
        let p = lines.iter().map(|l| esc(l)).collect::<Vec<_>>().join("<br>");
        parts.push(format!(r#"<p style="margin:0 0 12px">{}</p>"#, linkify(&p)));
    }
    if !chip_done {
        parts.push(chip(attachment.unwrap_or_default()));
    }
    let paras = parts.concat();
    let offices: String = company
        .offices
        .iter()
        .take(3)
        .enumerate()
        .map(|(i, o)| {
            let border = if i == 0 { "" } else { "border-left:1px solid #c9cfdc;" };
            let address = o.address.lines().map(|l| esc(l.trim())).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("<br>");
            format!(
                r#"<td valign="top" style="{border}padding:0 10px;font-size:10px;line-height:15px;color:#5a6480"><b style="display:block;color:#1b2552;font-size:11.5px">{}</b>{address}</td>"#,
                esc(&o.label)
            )
        })
        .collect();
    let contact: String = [&company.website, &company.phone].iter().filter(|v| !v.trim().is_empty()).map(|v| format!(" · {}", esc(v.trim()))).collect();
    let noreply = if sender.starts_with("no-reply") { ". Mohon jangan membalas email ini / Please do not reply" } else { "" };
    format!(
        r#"<!doctype html><html><body style="margin:0;background:#eef2f8;font-family:Arial,Helvetica,sans-serif;color:#1b2552">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="background:#eef2f8;padding:28px 0"><tr><td align="center">
<table role="presentation" width="600" cellpadding="0" cellspacing="0" style="max-width:600px;width:100%;background:#fff;border:1px solid #d7dbe6;border-radius:12px;overflow:hidden">
<tr><td style="padding:18px 28px;border-bottom:1px solid #e3e7ef"><table role="presentation" width="100%" cellpadding="0" cellspacing="0"><tr><td><img src="{base}/static/brand/wisezone-light.png" alt="Wise Zone" height="34" style="display:block;height:34px;width:auto"></td><td align="right">{badge}</td></tr></table></td></tr>
<tr><td style="padding:26px 28px 14px;font-size:14px;line-height:22px;color:#2a3352">{paras}</td></tr>
<tr><td style="background:#f6f8fb;border-top:1px solid #e3e7ef;padding:16px 28px">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="border-bottom:1px solid #e3e7ef;padding-bottom:12px;margin-bottom:10px"><tr>{offices}</tr></table>
<p style="margin:10px 0 0;text-align:center;font-size:11px;line-height:17px;color:#5a6480"><b style="color:#1b2552">{legal}</b>{contact}<br>Email ini dikirim dari / Sent from {sender}{noreply}.</p>
</td></tr></table></td></tr></table></body></html>"#,
        sender = esc(&sender),
        legal = esc(&company.legal_name())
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
