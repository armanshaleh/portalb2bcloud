//! One error type for every handler. Form flows use `Flash` to bounce back with a message.

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("not found")]
    NotFound,
    #[allow(dead_code)]
    #[error("forbidden")]
    Forbidden,
    /// 403 page naming the minimum level for the page (e.g. "C Level").
    #[error("forbidden")]
    ForbiddenLevel(&'static str),
    #[error("sign-in required")]
    Unauthenticated,
    /// The session cookie is there but the session ended (4 hours idle, or signed out elsewhere).
    #[error("session ended")]
    SessionExpired,
    /// Plain redirect (no message).
    #[error("redirect")]
    Redirect(String),
    #[error("{0}")]
    BadRequest(String),
    /// Redirect to `to` and show `msg` as an error toast.
    #[error("{msg}")]
    Flash { to: String, msg: String },
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn flash(to: impl Into<String>, msg: impl Into<String>) -> Self {
        Self::Flash { to: to.into(), msg: msg.into() }
    }

    /// Message raised by a database guard trigger (`RAISE EXCEPTION ... ERRCODE P0001`).
    pub fn guard_message(&self) -> Option<String> {
        if let AppError::Db(sqlx::Error::Database(e)) = self {
            if e.code().as_deref() == Some("P0001") {
                return Some(e.message().to_string());
            }
        }
        None
    }

    pub fn is_unique_violation(&self) -> bool {
        matches!(self, AppError::Db(sqlx::Error::Database(e)) if e.code().as_deref() == Some("23505"))
    }
}

/// Converts a database guard error into a flash for the given page; other errors pass through.
pub fn guard_to_flash(err: AppError, to: &str) -> AppError {
    match err.guard_message() {
        Some(msg) => AppError::flash(to, msg),
        None => err,
    }
}

fn error_page(status: StatusCode, title: &str, body: &str) -> Response {
    let (icon, note) = match status {
        StatusCode::NOT_FOUND => ("search", "Kode 404"),
        StatusCode::FORBIDDEN => ("lock", "Kode 403"),
        _ => ("alert-triangle", ""),
    };
    let note = if note.is_empty() { format!("{} {}", crate::i18n::tr("Code"), status.as_u16()) } else { note.replace("Kode", &crate::i18n::tr("Code")) };
    crate::render::system_page(status, crate::render::SystemPage { icon, title, body, note, action: Some(("/", "Back to Overview")), warning: false })
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::NotFound => error_page(StatusCode::NOT_FOUND, "Page not found", "The link you opened is wrong or the page has moved."),
            AppError::Forbidden => error_page(StatusCode::FORBIDDEN, "You do not have access", "This page needs a higher account level. Ask the Administrator to raise your account level if needed."),
            AppError::ForbiddenLevel(level) => {
                let body = format!("{} {}. {}", crate::i18n::tr("This page is only for the level"), crate::i18n::tr(level), crate::i18n::tr("Ask the Administrator to raise your account level if needed."));
                crate::render::system_page(
                    StatusCode::FORBIDDEN,
                    crate::render::SystemPage { icon: "lock", title: "You do not have access", body: &body, note: format!("{} 403", crate::i18n::tr("Code")), action: Some(("/", "Back to Overview")), warning: false },
                )
            }
            AppError::Unauthenticated => Redirect::to("/auth").into_response(),
            AppError::SessionExpired => (
                StatusCode::SEE_OTHER,
                [(header::LOCATION, "/session-expired".to_string()), (header::SET_COOKIE, "wc_session=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax".to_string())],
            )
                .into_response(),
            AppError::Redirect(to) => Redirect::to(&to).into_response(),
            AppError::BadRequest(msg) => error_page(StatusCode::BAD_REQUEST, "Invalid request", &html_escape(&msg)),
            AppError::Flash { to, msg } => {
                let cookie = crate::flash::cookie_value("error", &msg);
                (StatusCode::SEE_OTHER, [(header::LOCATION, to), (header::SET_COOKIE, cookie)]).into_response()
            }
            AppError::Db(e) => {
                tracing::error!(error = %e, "database error");
                error_page(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong", "The request could not be completed. Please try again.")
            }
            AppError::Internal(e) => {
                tracing::error!(error = %e, "internal error");
                error_page(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong", "The request could not be completed. Please try again.")
            }
        }
    }
}

pub fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
