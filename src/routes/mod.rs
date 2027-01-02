pub mod api;
pub mod am;
pub mod api_v1;
pub mod cert_docs;
pub mod collections;
mod coverage;
pub mod billing_pdf;
pub mod jobs;
pub mod client;
pub mod ops;
pub mod paging;
pub mod procurement;
pub mod public;
pub mod quote_terms;
pub mod docs;
pub mod sof;
pub mod doc_mail;
pub mod sales;
pub mod services;
pub mod settings_page;
pub mod shared;
pub mod spk;
pub mod wo_colo;
pub mod wo_verify;
pub mod staff;

use axum::extract::FromRequestParts;
use crate::state::AppState;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use tower_http::trace::TraceLayer;

const MB: usize = 1024 * 1024;

/// CSRF defence: state-changing requests must come from our own origin
/// (Origin, or Referer as fallback). Machine endpoints under /api/public use Bearer secrets instead.
async fn same_origin(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let unsafe_method = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if unsafe_method && !req.uri().path().starts_with("/api/public/") {
        let h = req.headers();
        let source = h.get(header::ORIGIN).or_else(|| h.get(header::REFERER)).and_then(|v| v.to_str().ok()).unwrap_or("");
        let host = h.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
        let app = state.cfg.app_url.as_str();
        let matches_host = |s: &str| {
            let rest = s.split_once("://").map(|(_, r)| r).unwrap_or("");
            let authority = rest.split('/').next().unwrap_or("");
            !authority.is_empty() && authority == host
        };
        let ok = source == app || source.starts_with(&format!("{app}/")) || matches_host(source);
        if !ok {
            return (StatusCode::FORBIDDEN, "Cross-site request blocked").into_response();
        }
    }
    next.run(req).await
}

/// Resolves the client address once (peer, or proxy header when TRUST_PROXY) and exposes it to handlers
/// in an internal header that clients cannot set themselves.
async fn client_ip(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let peer = req.extensions().get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map(|c| c.0.ip());
    let ip = crate::auth::resolve_client_ip(req.headers(), peer, state.cfg.trust_proxy);
    req.headers_mut().remove(crate::auth::CLIENT_IP_HEADER);
    if let Ok(v) = HeaderValue::from_str(&ip) {
        req.headers_mut().insert(crate::auth::CLIENT_IP_HEADER, v);
    }
    next.run(req).await
}

pub const CSP: &str = "default-src 'self'; img-src 'self' data: blob: https://tile.openstreetmap.org; style-src 'self' 'unsafe-inline'; script-src 'self'; frame-src 'self'; frame-ancestors 'self'; form-action 'self'; base-uri 'none'; object-src 'none'";

async fn not_found() -> crate::error::AppError {
    crate::error::AppError::NotFound
}

/// "Sesi berakhir" (kanvas): after 4 hours without activity the session ends; sign in again.
async fn session_expired() -> Response {
    crate::render::system_page(
        axum::http::StatusCode::OK,
        crate::render::SystemPage {
            icon: "clock",
            title: "Your session has ended",
            body: "For security you are signed out automatically after 4 hours without activity. Sign in again to continue.",
            note: crate::i18n::tr("Unsaved changes are lost."),
            action: Some(("/auth", "Sign In Again")),
            warning: false,
        },
    )
}

/// Maintenance mode (kanvas "Sedang pemeliharaan"): switched on from Settings, or with `MAINTENANCE_UNTIL` (e.g. "03:00 WIB").
/// Everyone sees the maintenance notice except Administrator and C-level; sign-in, static files, health check and machine
/// endpoints keep working. Network services are not affected.
async fn maintenance(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let open = ["/static/", "/api/public/", "/app/_app/"].iter().any(|p| path.starts_with(p))
        || ["/healthz", "/auth", "/auth/2fa", "/captcha.svg", "/logout", "/session-expired", "/api/v1/i18n"].contains(&path);
    if open {
        return next.run(req).await;
    }
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let (until, note) = match env("MAINTENANCE_UNTIL") {
        Some(until) => (until, env("MAINTENANCE_NOTE").unwrap_or_default()),
        // A database problem must not show the notice by itself.
        None => match crate::settings::Maintenance::load(&state.db).await {
            Ok(m) if m.on => (m.until, m.note),
            _ => return next.run(req).await,
        },
    };
    let (mut parts, body) = req.into_parts();
    let user = crate::auth::MaybeUser::from_request_parts(&mut parts, &state).await;
    let req = Request::from_parts(parts, body);
    if matches!(user, Ok(crate::auth::MaybeUser(Some(ref u))) if matches!(u.level.as_deref(), Some("ADMINISTRATOR" | "CLEVEL"))) {
        return next.run(req).await;
    }
    let body = format!(
        "{} {}. {}",
        crate::i18n::tr("The Wise Zone portal is under maintenance and is back at about"),
        until.trim(),
        crate::i18n::tr("Your network and server services keep running normally.")
    );
    let mut res = crate::render::system_page(
        axum::http::StatusCode::SERVICE_UNAVAILABLE,
        crate::render::SystemPage {
            icon: "settings",
            title: "Under maintenance",
            body: &body,
            note,
            action: None,
            warning: true,
        },
    );
    res.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("600"));
    // Tells the app, already open in a browser, to reload into this page.
    res.headers_mut().insert("x-wz-maintenance", HeaderValue::from_static("1"));
    res
}

async fn security_headers(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    h.insert("permissions-policy", HeaderValue::from_static("camera=(), microphone=(), geolocation=(self)"));
    if !h.contains_key(header::X_FRAME_OPTIONS) {
        h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("SAMEORIGIN"));
    }
    // The SvelteKit entry page sets its own policy (same rules plus the hashes of its bootstrap script).
    if !h.contains_key(header::CONTENT_SECURITY_POLICY) {
        h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    }
    let html = h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with("text/html"));
    if html {
        // Prefetch sidebar links on hover / touch (Chromium); the rules file keeps CSP free of inline scripts.
        h.insert("speculation-rules", HeaderValue::from_static("\"/speculation-rules.json\""));
    }
    if !h.contains_key(header::CACHE_CONTROL) {
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    res
}

/// Speculation rules: only the navigation menu (plain GET pages without side effects) is prefetched.
async fn speculation_rules() -> Response {
    (
        [(header::CONTENT_TYPE, "application/speculationrules+json"), (header::CACHE_CONTROL, "public, max-age=3600")],
        r#"{"prefetch":[{"source":"document","where":{"selector_matches":".nav a[href], .mobile-menu a.menu-item[href]"},"eagerness":"moderate"}]}"#,
    )
        .into_response()
}

pub fn router(state: AppState) -> Router {
    let uploads = Router::new()
        .route("/register", get(public::register_page).post(public::register))
        .layer(DefaultBodyLimit::max(60 * MB))
        .merge(
            Router::new()
                .route("/user/billing/{id}/attachments", post(client::upload_attachment))
                .route("/user/billing/{id}/accept", post(sales::client_accept))
                .route("/backend/billing/{id}/accept", post(sales::staff_accept))
                .route("/backend/billing/{id}/tax-invoice", post(ops::upload_tax_invoice))
                .route("/backend/docs/{id}/sign", post(docs::staff_sign))
                .route("/account/signature", post(shared::signature_upload))
                .route("/backend/procurement/{id}/step/{action}", post(procurement::step))
                .route("/user/docs/{id}/sign", post(docs::client_sign))
                .route("/user/handover/{id}/approve", post(docs::client_approve_bast))
                .route("/q/{token}/accept", post(sales::public_accept))
                .route("/user/documents/{id}", post(client::reupload_document))
                .route("/user/verification", post(client::advanced_verification))
                .route("/user/tickets", get(client::tickets).post(client::ticket_create))
                .route("/backend/contracts", get(staff::contracts).post(staff::upload_contract))
                .layer(DefaultBodyLimit::max(11 * MB)),
        )
        // Up to 10 photos (3 MB each after compression) plus a report PDF.
        .merge(Router::new().route("/backend/wo/{id}/files", post(spk::upload)).layer(DefaultBodyLimit::max(45 * MB)))
        // An announcement with up to 5 attachments.
        .merge(Router::new().route("/backend/announcements", get(staff::announcements).post(staff::create_announcement)).layer(DefaultBodyLimit::max(52 * MB)));

    Router::new()
        // Public
        .route("/", get(public::index))
        .route("/healthz", get(public::healthz))
        .route("/session-expired", get(session_expired))
        .route("/speculation-rules.json", get(speculation_rules))
        .route("/static/{*path}", get(public::static_file))
        .route("/captcha.svg", get(public::captcha))
        .route("/q/{token}", get(sales::public_quote))
        .route("/q/{token}/pdf", get(sales::public_quote_pdf))
        .route("/auth", get(public::login_page).post(public::login))
        .route("/logout", post(public::logout))
        .route("/forgot-password", get(public::forgot_page).post(public::forgot))
        .route("/reset-password", get(public::reset_page).post(public::reset))
        // Shared signed-in
        .route("/account", get(shared::account_page))
        .route("/account/password", post(shared::account_password))
        .route("/account/signature", get(shared::signature_image))
        .route("/account/signature/delete", post(shared::signature_delete))
        .route("/account/profile", post(shared::account_profile))
                .route("/account/preferences", post(shared::account_prefs))
        .route("/account/2fa/start", post(shared::twofa_start))
        .route("/account/2fa/confirm", post(shared::twofa_confirm))
        .route("/account/2fa/disable", post(shared::twofa_disable))
        .route("/account/2fa/recovery", post(shared::twofa_recovery))
        .route("/lang/{lang}", get(shared::set_language))
        .route("/auth/2fa", get(public::twofa_page).post(public::twofa))
        .route("/notifications", get(shared::notifications_page))
        .route("/notifications/read-all", post(shared::notifications_read_all))
        .route("/notifications/{id}", get(shared::notification_open))
        .route("/files/legal/{id}", get(shared::file_legal))
        .route("/files/attachment/{id}", get(shared::file_attachment))
        .route("/files/tax-invoice/{id}", get(shared::file_tax_invoice))
        .route("/files/ticket/{id}", get(shared::file_ticket))
        .route("/files/ticket-reply/{id}", get(shared::file_ticket_reply))
        .route("/files/contract/{id}", get(shared::file_contract))
        .route("/files/announcement/{id}", get(shared::file_announcement))
        .route("/files/billing/{id}/pdf", get(billing_pdf::billing_pdf))
        // Customer
        .route("/user/dashboard", get(client::dashboard))
        .route("/user/contacts", post(client::save_contacts))
        .route("/user/orders", get(client::orders).post(client::create_order))
        .route("/user/inquiries", post(client::create_inquiry))
        .route("/user/verification", get(client::verification_page))
        .route("/user/services", get(client::services))
        .route("/user/services/{id}", get(client::service_view))
        .route("/user/contracts", get(client::contracts))
        .route("/user/contracts/{id}", get(client::contract_view))
        .route("/user/billing", get(client::billing))
        .route("/user/billing/{id}", get(client::billing_doc))
        .route("/user/tickets/new", get(client::ticket_new))
        .route("/user/tickets/{id}", get(client::ticket_view))
        .route("/user/tickets/{id}/reply", post(client::ticket_reply))
        .route("/user/network", get(client::network))
        .route("/user/announcements", get(client::announcements))
        // Staff
        .route("/backend/dashboard", get(staff::dashboard))
        .route("/backend/customers/{id}", get(staff::customer_detail))
        .route("/backend/customers/{id}/status", post(staff::customer_status))
        .route("/backend/customers/{id}/notes", post(staff::customer_note))
        .route("/backend/customers/{id}/documents/{doc}/review", post(staff::review_document))
        .route("/backend/customers/{id}/archive", post(staff::archive_customer))
        .route("/backend/customers/{id}/merge-invoices", post(staff::merge_invoices))
        .route("/backend/customers/{id}/address", post(staff::customer_address))
        .route("/backend/users", get(staff::users))
        .route("/backend/users/staff", post(staff::create_staff))
        .route("/backend/users/{id}/password", post(staff::set_password))
        .route("/backend/users/{id}/reset-link", post(staff::send_reset_link))
        .route("/backend/users/{id}/active", post(staff::set_active))
        .route("/backend/users/{id}/roles", post(staff::set_roles))
        .route("/backend/users/{id}/reset-2fa", post(staff::reset_2fa))
        .route("/backend/invitations", get(staff::invitations_redirect).post(staff::create_invitation))
        .route("/backend/invitations/{id}/revoke", post(staff::revoke_invitation))
        .route("/backend/wo", get(spk::list).post(spk::create))
        .route("/backend/procurement", get(procurement::list).post(procurement::create))
        .route("/backend/procurement/new", get(procurement::new_form))
        .route("/backend/procurement/report", get(procurement::report_redirect))
        .route("/backend/reports/costs", get(procurement::report))
        .route("/backend/procurement/vendors", get(procurement::vendors).post(procurement::vendor_create))
        .route("/backend/procurement/vendors/{id}", get(procurement::vendor_edit).post(procurement::vendor_update))
        .route("/backend/procurement/vendors/{id}/archive", post(procurement::vendor_archive))
        .route("/backend/procurement/{id}", get(procurement::view).post(procurement::update))
        .route("/backend/procurement/{id}/review", post(procurement::review))
        .route("/backend/procurement/{id}/send", post(procurement::send))
        .route("/backend/procurement/{id}/cancel", post(procurement::cancel))
        .route("/files/po/{id}/pdf", get(procurement::pdf))
        .route("/files/po/{id}/f/{fid}", get(procurement::file))
        .route("/backend/customers/{id}/promises", post(collections::add_promise))
        .route("/backend/services/tasks/{id}", post(collections::close_task))
        .route("/backend/sales/followups/{id}/done", post(collections::followup_done))
        .route("/backend/wo/{id}", get(spk::view))
        .route("/backend/wo/{id}/status", post(spk::advance))
        .route("/backend/wo/{id}/report", post(spk::report))
        .route("/backend/wo/{id}/cancel", post(spk::cancel))
        .route("/backend/wo/{id}/colo", post(wo_colo::save_info))
        .route("/backend/wo/{id}/colo/check", post(wo_colo::check))
        .route("/backend/wo/{id}/colo/private", post(wo_colo::confirm_private))
        .route("/backend/wo/{id}/colo/device", post(wo_colo::add_device))
        .route("/backend/wo/{id}/colo/device/{did}", post(wo_colo::save_device))
        .route("/backend/wo/{id}/colo/device/{did}/delete", post(wo_colo::delete_device))
        .route("/backend/wo/{id}/colo/password/{what}", get(wo_colo::reveal))
        .route("/user/docs/{id}/access", get(wo_colo::customer_access))
        .route("/user/docs/{id}/access/password", get(wo_colo::customer_password))
        .route("/user/docs/{id}/private-ip", post(wo_colo::customer_private_ip))
        .route("/files/spk/{id}/pdf", get(spk::pdf))
        .route("/files/spk/{id}/tech/{who}", get(wo_verify::staff_photo))
        .merge(Router::new().route("/backend/wo/{id}/tech/{who}", post(wo_verify::upload_photo)).layer(DefaultBodyLimit::max(12 * MB)))
        .route("/v/{token}", get(wo_verify::page))
        .route("/v/{token}/logo", get(wo_verify::logo))
        .route("/v/{token}/photo/{n}", get(wo_verify::public_photo))
        .route("/files/spk/{id}/f/{fid}", get(spk::file))
        .route("/backend/docs", get(docs::staff_list))
        .route("/backend/docs/{id}", get(docs::staff_view).post(docs::staff_save))
        .route("/backend/docs/{id}/review", post(docs::staff_review))
        .route("/backend/docs/{id}/cancel", post(docs::staff_cancel))
        .route("/user/docs/{id}", get(docs::client_view).post(docs::client_save))
        .route("/files/docs/{id}/pdf", get(docs::pdf))
        .route("/files/docs/{id}/signed", get(docs::signed_file))
        .route("/backend/sales", get(sales::sales))
        .route("/backend/sales/prospects", post(sales::create_prospect))
        .route("/backend/sales/coverage", post(coverage::create))
        .route("/backend/sales/prospects/{id}", get(sales::prospect).post(sales::update_prospect))
        .route("/backend/sales/prospects/{id}/status", post(sales::prospect_status))
        .route("/backend/billing/{id}/send-quote", post(sales::send_quotation))
        .route("/backend/products", get(staff::products).post(staff::create_product))
        .route("/backend/products/{id}/toggle", post(staff::toggle_product))
        .route("/backend/products/new", get(staff::product_form))
        .route("/backend/products/{id}", get(staff::product_form).post(staff::update_product))
        .route("/backend/categories", post(staff::create_category))
        .route("/backend/categories/{id}", post(staff::update_category))
        .route("/backend/categories/{id}/delete", post(staff::delete_category))
        .route("/backend/customers/{id}/manager", post(am::move_customer))
        .route("/backend/sales/prospects/{id}/manager", post(am::move_prospect))
        .route("/backend/prices", post(staff::save_price))
        .route("/backend/prices/{id}/delete", post(staff::delete_price))
        .route("/backend/orders", get(staff::orders))
        .route("/backend/orders/{id}/review", post(staff::review_order))
        .route("/backend/inquiries/{id}/reject", post(staff::reject_inquiry))
        .route("/backend/inquiries/{id}/file", get(staff::inquiry_file))
        .route("/backend/orders/{id}/file", get(staff::order_file))
        .route("/backend/contracts/{id}", get(staff::contract_view))
        .route("/backend/contracts/{id}/delete", post(staff::delete_contract))
        .route("/backend/announcements/{id}/toggle", post(staff::toggle_announcement))
        .route("/backend/announcements/{id}/delete", post(staff::delete_announcement))
        .route("/backend/audit-logs", get(staff::audit_logs))
        .route("/backend/audit-logs/export.csv", get(staff::audit_csv))
        .route("/backend/settings", get(settings_page::show).post(settings_page::save))
        .route("/backend/settings/email-interval", post(settings_page::save_interval))
        .route("/backend/settings/maintenance", post(settings_page::save_maintenance))
        .route("/backend/quote-terms", get(quote_terms::editor))
        .route("/backend/quote-terms/new", post(quote_terms::create))
        .route("/backend/quote-terms/preview", post(quote_terms::preview))
        .route("/backend/quote-terms/{key}", post(quote_terms::save))
        .route("/backend/quote-terms/{id}/delete", post(quote_terms::delete))
        .route("/backend/settings/noreply/test", post(settings_page::test_noreply))
        .route("/backend/settings/smtp/{mailbox}", post(settings_page::save_smtp))
        .route("/backend/settings/smtp/{mailbox}/test", post(settings_page::test_smtp))
        .route("/backend/billing", get(ops::billing).post(ops::billing_create))
        .route("/backend/billing/new", get(ops::billing_new))
        .route("/backend/billing/recurring", post(ops::run_recurring_now))
        .route("/backend/billing/export/coretax.csv", get(ops::coretax_csv))
        .route("/backend/billing/{id}", get(ops::billing_doc))
        .route("/backend/billing/{id}/transition", post(ops::billing_transition))
        .route("/backend/billing/{id}/edit", get(ops::billing_edit).post(ops::billing_update))
        .route("/backend/billing/{id}/attachments/{aid}/review", post(ops::review_attachment))
        .route("/backend/services", get(services::list).post(services::create))
        .route("/backend/services/{id}", get(services::detail).post(services::update))
        .route("/backend/services/{id}/status", post(services::set_status))
        .route("/backend/reports", get(ops::reports))
        .route("/backend/reports/export.xlsx", get(ops::reports_xlsx))
        .route("/backend/tickets", get(ops::tickets))
        .route("/backend/tickets/{id}", get(ops::ticket_view))
        .route("/backend/tickets/{id}/status", post(ops::ticket_status))
        .route("/backend/tickets/{id}/reply", post(ops::ticket_reply))
        .route("/backend/tickets/{id}/priority", post(ops::ticket_priority))
        .route("/backend/monitors", get(ops::monitors).post(ops::save_monitor))
        .route("/backend/monitors/token", post(ops::save_kuma_token))
        .route("/backend/monitors/{id}", get(ops::monitor_edit))
        .route("/backend/monitors/{id}/access", post(ops::monitor_access))
        .route("/backend/monitors/{id}/delete", post(ops::delete_monitor))
        // Machine endpoints
        .route("/api/v1/me", get(api_v1::me))
        .route("/api/v1/i18n", get(api_v1::i18n))
        .route("/api/v1/users", get(api_v1::users))
        .route("/app", get(api_v1::app_files))
        .route("/app/", get(api_v1::app_files))
        .route("/app/{*path}", get(api_v1::app_files))
        .route("/api/public/cron/billing-lifecycle", post(api::cron_lifecycle))
        .route("/api/public/uptime/webhook", post(api::uptime_webhook))
        .layer(DefaultBodyLimit::max(MB))
        .merge(uploads)
        .fallback(not_found)
        .layer(middleware::from_fn_with_state(state.clone(), maintenance))
        .layer(middleware::from_fn(api_v1::json_actions))
        .layer(middleware::from_fn(api_v1::app_redirect))
        .layer(middleware::from_fn_with_state(state.clone(), same_origin))
        .layer(middleware::from_fn_with_state(state.clone(), client_ip))
        .layer(middleware::from_fn(security_headers))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
