//! One error type for every handler. Form flows use `Flash` to bounce back with a message.

use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("not found")]
    NotFound,
    #[allow(dead_code)]
    #[error("forbidden")]
    Forbidden,
    #[error("sign-in required")]
    Unauthenticated,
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
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<title>{title} · Wise Zone</title><link rel=\"stylesheet\" href=\"/static/app.css\"></head>\
<body class=\"center-page\"><div class=\"card narrow\"><h1>{title}</h1><p class=\"muted\">{body}</p>\
<p><a class=\"btn\" href=\"/\">Back to portal</a></p></div></body></html>"
    );
    (status, Html(html)).into_response()
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::NotFound => error_page(StatusCode::NOT_FOUND, "Not found", "This page or record does not exist, or you cannot access it."),
            AppError::Forbidden => error_page(StatusCode::FORBIDDEN, "Access denied", "Your account does not have permission for this page."),
            AppError::Unauthenticated => Redirect::to("/auth").into_response(),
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
