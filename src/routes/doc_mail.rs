//! Email dokumen tagihan ke pelanggan (kanvas e-inv, e-paid): faktur tagihan terbit (dari mailbox Billing, PDF
//! terlampir) dan pembayaran diterima (dari mailbox Finance, PAID INV terlampir). Dikirim lewat antrean email.

use super::billing_pdf::build_pdf;
use super::shared::{BillingDoc, DOC_SELECT};
use crate::error::AppResult;
use crate::mail::{bilingual, date_en, date_id, line_badge, one_line};
use crate::render::format_idr;
use crate::settings::{CompanySettings, Mailbox};
use crate::state::AppState;
use uuid::Uuid;

async fn load(state: &AppState, id: Uuid) -> AppResult<Option<BillingDoc>> {
    Ok(sqlx::query_as(&format!("{DOC_SELECT} WHERE d.id = $1")).bind(id).fetch_optional(&state.db).await?)
}

fn badge(doc: &BillingDoc) -> String {
    match line_badge(doc.service_line.as_deref()) {
        "" => String::new(),
        l => format!("@@ {l}\n\n"),
    }
}

/// Faktur tagihan disetujui → email ke kontak Keuangan pelanggan dengan PDF faktur tagihan.
pub async fn invoice_issued(state: &AppState, id: Uuid, actor: Option<(Uuid, &str)>) -> AppResult<()> {
    let Some(doc) = load(state, id).await? else { return Ok(()) };
    if doc.doc_type != "INV" || doc.customer_id.is_none() {
        return Ok(());
    }
    let Some(to) = super::sales::recipient_email(state, &doc).await? else { return Ok(()) };
    let company = CompanySettings::load(&state.db, &state.cfg).await?;
    let number = doc.doc_number.clone().unwrap_or_default();
    let due = doc.due_date.map(date_id).unwrap_or_else(|| "-".into());
    let months = ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];
    let (period, period_en) = if doc.is_recurring {
        use chrono::Datelike;
        (format!("| Periode: {} {}\n", months[doc.issue_date.month0() as usize], doc.issue_date.year()), format!("| Period: {}\n", doc.issue_date.format("%B %Y")))
    } else {
        (String::new(), String::new())
    };
    let due_en = doc.due_date.map(date_en).unwrap_or_else(|| "-".into());
    let accounts = company.payment_lines(doc.customer_type == "ENT");
    let account = accounts.first().map(|a| one_line(a)).unwrap_or_else(|| "[NOMOR REKENING]".into());
    let body = format!(
        "{}# Faktur tagihan terbit\n\nYth. {},\n\n| Nomor: {number}\n{period}| Total: {}\n| Jatuh Tempo: {due}\n\n\
         ~ Transfer ke rekening perusahaan {account} dan cantumkan nomor faktur tagihan di berita transfer.\n\n\
         [[Lihat Faktur Tagihan]] {}/user/billing/{id}",
        badge(&doc),
        one_line(&doc.customer_name),
        format_idr(doc.total),
        state.cfg.app_url,
    );
    let en = format!(
        "# Invoice issued\n\nDear {},\n\n| Invoice Number: {number}\n{period_en}| Total: {}\n| Due Date: {due_en}\n\n\
         ~ Transfer to the company account {account} and put the invoice number in the transfer note.\n\n\
         [[View Invoice]] {}/user/billing/{id}",
        one_line(&doc.customer_name),
        format_idr(doc.total),
        state.cfg.app_url,
    );
    let body = bilingual(&body, &en);
    let subject = bilingual(&format!("Faktur Tagihan {number} · jatuh tempo {due}"), &format!("Invoice {number} · due {due_en}"));
    let (pdf, file) = build_pdf(state, doc, None).await?;
    crate::mail::deliver(
        state,
        crate::mail::Outgoing {
            mailbox: Some(Mailbox::Billing),
            to: &to,
            subject: &subject,
            body,
            reply_to: Some(company.finance_email()),
            attachment: Some((format!("{file}.pdf"), pdf, "application/pdf")),
            actor,
            priority: 3,
        },
    )
    .await
    .map_err(|e| anyhow::anyhow!(e))?;
    Ok(())
}

/// Faktur tagihan lunas → email "pembayaran diterima" dengan kuitansi.
pub async fn invoice_paid(state: &AppState, id: Uuid, actor: Option<(Uuid, &str)>) -> AppResult<()> {
    let Some(doc) = load(state, id).await? else { return Ok(()) };
    if doc.doc_type != "INV" || doc.customer_id.is_none() || doc.status != "PAID" {
        return Ok(());
    }
    let Some(to) = super::sales::recipient_email(state, &doc).await? else { return Ok(()) };
    let company = CompanySettings::load(&state.db, &state.cfg).await?;
    let number = doc.doc_number.clone().unwrap_or_default();
    let paid = doc
        .paid_at
        .map(|t| date_id(t.with_timezone(&chrono::FixedOffset::east_opt(state.cfg.tz_offset_hours * 3600).unwrap_or_else(|| chrono::FixedOffset::east_opt(7 * 3600).expect("offset"))).date_naive()))
        .unwrap_or_else(|| "-".into());
    let paid_en = doc.paid_at.map(|t| date_en((t + chrono::Duration::hours(state.cfg.tz_offset_hours.into())).date_naive())).unwrap_or_else(|| "-".into());
    let body = format!(
        "{}# Terima kasih, pembayaran diterima\n\nYth. {},\n\n| Faktur tagihan: {number}\n| Dibayar: {paid}\n| Jumlah: {}\n| Status: LUNAS\n\n\
         [[Lihat Tagihan]] {}/user/billing/{id}\n\n~ Faktur pajak dikirim terpisah setelah terbit.",
        badge(&doc),
        one_line(&doc.customer_name),
        format_idr(doc.total),
        state.cfg.app_url,
    );
    let en = format!(
        "# Thank you, payment received\n\nDear {},\n\n| Invoice Number: {number}\n| Paid On: {paid_en}\n| Amount: {}\n| Status: PAID\n\n\
         [[View Billing]] {}/user/billing/{id}\n\n~ The tax invoice is sent separately once issued.",
        one_line(&doc.customer_name),
        format_idr(doc.total),
        state.cfg.app_url,
    );
    let body = bilingual(&body, &en);
    let subject = bilingual(&format!("Pembayaran diterima · {number}"), &format!("Payment received · {number}"));
    let (pdf, file) = build_pdf(state, doc, None).await?;
    let name = if file.starts_with("PAID-") { format!("{file}.pdf") } else { format!("PAID-{file}.pdf") };
    crate::mail::deliver(
        state,
        crate::mail::Outgoing { mailbox: Some(Mailbox::Finance), to: &to, subject: &subject, body, reply_to: Some(company.finance_email()), attachment: Some((name, pdf, "application/pdf")), actor, priority: 3 },
    )
    .await
    .map_err(|e| anyhow::anyhow!(e))?;
    Ok(())
}

/// Faktur pajak terbit (kanvas e-tax) dari mailbox Finance, PDF terlampir. `false` bila tidak ada penerima.
pub async fn tax_invoice(state: &AppState, id: Uuid, nsfp: &str, pdf: Vec<u8>, actor: Option<(Uuid, &str)>) -> AppResult<bool> {
    let Some(doc) = load(state, id).await? else { return Ok(false) };
    let Some(to) = super::sales::recipient_email(state, &doc).await? else { return Ok(false) };
    let company = CompanySettings::load(&state.db, &state.cfg).await?;
    let number = doc.doc_number.clone().unwrap_or_default();
    let body = format!(
        "{}# Faktur pajak terbit\n\nYth. {}, berikut faktur pajak PPN untuk pembayaran Anda:\n\n| Faktur Tagihan: {number}\n| Nomor Seri Faktur Pajak: {}\n| DPP: {}\n| PPN 12%: {}\n\n\
         ~ Faktur pajak juga dapat dicek di sistem DJP. Untuk pertanyaan perpajakan, balas email ini.",
        badge(&doc),
        one_line(&doc.customer_name),
        one_line(nsfp),
        format_idr(doc.dpp),
        format_idr(doc.vat),
    );
    let en = format!(
        "# Tax invoice issued\n\nDear {}, here is the VAT tax invoice for your payment:\n\n| Invoice Number: {number}\n| Tax Invoice Serial Number: {}\n| Tax Base (DPP): {}\n| VAT 12%: {}\n\n\
         ~ The tax invoice can also be checked in the DJP system. For tax questions, reply to this email.",
        one_line(&doc.customer_name),
        one_line(nsfp),
        format_idr(doc.dpp),
        format_idr(doc.vat),
    );
    let body = bilingual(&body, &en);
    let subject = bilingual(&format!("Faktur Pajak PPN · {number}"), &format!("VAT Tax Invoice · {number}"));
    let name = format!("Faktur-Pajak-{}.pdf", number.replace(['/', ' '], "-"));
    crate::mail::deliver(
        state,
        crate::mail::Outgoing { mailbox: Some(Mailbox::Finance), to: &to, subject: &subject, body, reply_to: Some(company.finance_email()), attachment: Some((name, pdf, "application/pdf")), actor, priority: 3 },
    )
    .await
    .map_err(|e| anyhow::anyhow!(e))?;
    Ok(true)
}

/// Kirim tanpa menggagalkan aksi yang memicunya (kesalahan hanya dicatat).
pub async fn after_issue(state: &AppState, id: Uuid, actor: Option<(Uuid, &str)>) {
    if let Err(e) = invoice_issued(state, id, actor).await {
        tracing::warn!(error = %e, %id, "invoice email not queued");
    }
}

pub async fn after_paid(state: &AppState, id: Uuid, actor: Option<(Uuid, &str)>) {
    if let Err(e) = invoice_paid(state, id, actor).await {
        tracing::warn!(error = %e, %id, "receipt email not queued");
    }
}
