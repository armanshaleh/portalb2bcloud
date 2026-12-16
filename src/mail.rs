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
    let msg = match attachment {
        None => builder.header(ContentType::TEXT_PLAIN).body(body)?,
        Some((name, bytes, mime)) => builder.multipart(
            lettre::message::MultiPart::mixed()
                .singlepart(lettre::message::SinglePart::plain(body))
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
}

/// Sends through the mailbox's own SMTP account (else the no-reply server) and records every email in the audit
/// log: recipient, subject, account, attachment name and result — never the body. Returns whether it was sent.
pub async fn deliver(state: &crate::state::AppState, m: Outgoing<'_>) -> anyhow::Result<bool> {
    let (smtp, via) = crate::settings::smtp_route(state, m.mailbox).await;
    let attachment_name = m.attachment.as_ref().map(|a| a.0.clone());
    let result = send_with(smtp.as_ref(), m.to, m.subject, m.body, m.reply_to, m.attachment).await;
    let (action, error) = match &result {
        Ok(true) => ("email.sent", None),
        Ok(false) => ("email.not_sent", Some("SMTP not configured".to_string())),
        Err(e) => ("email.failed", Some(e.to_string())),
    };
    let details = serde_json::json!({ "to": m.to, "subject": m.subject, "via": via, "attachment": attachment_name, "error": error });
    if let Err(e) = crate::util::audit(&state.db, m.actor.map(|a| a.0), m.actor.map(|a| a.1), action, "email", None, Some(details)).await {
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
