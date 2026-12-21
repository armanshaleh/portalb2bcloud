//! Wise Zone B2B portal — PT Arta Teletama Teknologi.
//! Rust (axum) + PostgreSQL rewrite of the former TanStack Start + Supabase app.

mod auth;
mod calc;
mod config;
mod error;
mod flash;
mod i18n;
mod mail;
mod render;
mod routes;
mod security;
mod seed;
mod settings;
mod signature;
mod state;
mod storage;
mod util;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use sqlx::postgres::PgPoolOptions;
use state::{AppState, Inner};
use std::sync::Arc;
use std::time::Duration;

#[derive(Parser)]
#[command(name = "wisecloud-portal", version, about = "Wise Zone B2B portal")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the web server (default).
    Serve,
    /// Apply database migrations and exit.
    Migrate,
    /// Create (or promote) a superuser. Password is read from SUPERUSER_PASSWORD or prompted.
    CreateSuperuser {
        #[arg(long)]
        email: String,
        #[arg(long, default_value = "Superuser")]
        name: String,
    },
    /// Run the billing lifecycle once and exit (for system cron instead of the built-in scheduler).
    Lifecycle,
    /// Create due recurring invoices once and exit.
    Recurring,
    /// Fill the portal with demo data (emails @demo.example.com). `--remove` deletes it again.
    /// Password for all demo logins: --password or DEMO_PASSWORD, else a random one is printed.
    SeedDemo {
        #[arg(long)]
        remove: bool,
        #[arg(long, env = "DEMO_PASSWORD")]
        password: Option<String>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx=warn,tower_http=info".into()))
        .init();
    let cli = Cli::parse();
    let cfg = config::Config::from_env()?;
    let db = PgPoolOptions::new()
        .max_connections(20)
        .acquire_timeout(Duration::from_secs(10))
        .connect(&cfg.database_url)
        .await
        .context("could not connect to PostgreSQL (DATABASE_URL)")?;
    sqlx::migrate!("./migrations").run(&db).await.context("migration failed")?;

    match cli.cmd.unwrap_or(Cmd::Serve) {
        Cmd::Migrate => {
            println!("Migrations applied.");
            Ok(())
        }
        Cmd::CreateSuperuser { email, name } => create_superuser(&db, &email, &name).await,
        Cmd::Lifecycle => {
            let state = build_state(cfg, db).await?;
            let n = routes::ops::run_lifecycle(&state).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            let m = routes::collections::run_all(&state).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("Lifecycle applied {n} stage(s); {m} task(s)/reminder(s).");
            Ok(())
        }
        Cmd::Recurring => {
            let state = build_state(cfg, db).await?;
            let n = routes::jobs::run_recurring(&state).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("Recurring billing created {n} invoice(s).");
            Ok(())
        }
        Cmd::SeedDemo { remove, password } => {
            let state = build_state(cfg, db).await?;
            seed::run(&state, password, remove).await
        }
        Cmd::Serve => serve(cfg, db).await,
    }
}

async fn build_state(cfg: config::Config, db: sqlx::PgPool) -> Result<AppState> {
    tokio::fs::create_dir_all(&cfg.storage_dir).await.with_context(|| format!("cannot create STORAGE_DIR {}", cfg.storage_dir.display()))?;
    Ok(AppState(Arc::new(Inner {
        tpl: render::build_env(cfg.tz_offset_hours),
        storage: storage::Storage::new(cfg.storage_dir.clone()),
        db,
        cfg,
    })))
}

async fn serve(cfg: config::Config, db: sqlx::PgPool) -> Result<()> {
    let bind = cfg.bind.clone();
    let state = build_state(cfg, db).await?;
    let none_yet: bool = sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM user_roles WHERE role = 'direktur')").fetch_one(&state.db).await?;
    if none_yet {
        tracing::warn!("no superuser yet — run: wisecloud-portal create-superuser --email you@company.com");
    }

    // Hourly housekeeping: billing lifecycle (idempotent) + expired sessions/reset tokens.
    let bg = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            if bg.cfg.internal_scheduler {
                match routes::ops::run_lifecycle(&bg).await {
                    Ok(n) if n > 0 => tracing::info!(applied = n, "billing lifecycle"),
                    Ok(_) => {}
                    Err(e) => tracing::error!(error = %e, "billing lifecycle failed"),
                }
                if let Err(e) = routes::collections::run_all(&bg).await {
                    tracing::error!(error = %e, "suspend tasks / follow-ups failed");
                }
                match routes::docs::run_auto_bast(&bg).await {
                    Ok(n) if n > 0 => tracing::info!(signed = n, "automatic handover reports"),
                    Ok(_) => {}
                    Err(e) => tracing::error!(error = %e, "automatic handover failed"),
                }
                match routes::jobs::run_recurring(&bg).await {
                    Ok(n) if n > 0 => tracing::info!(created = n, "recurring invoices"),
                    Ok(_) => {}
                    Err(e) => tracing::error!(error = %e, "recurring billing failed"),
                }
            }
            let _ = sqlx::query("DELETE FROM sessions WHERE expires_at < now()").execute(&bg.db).await;
            let _ = sqlx::query("DELETE FROM rate_limits WHERE window_start < now() - interval '1 day'").execute(&bg.db).await;
            let _ = sqlx::query("DELETE FROM captcha_nonces WHERE expires_at < now()").execute(&bg.db).await;
            // The audit log keeps the history; the queue itself only needs recent rows.
            let _ = sqlx::query("DELETE FROM email_outbox WHERE status <> 'QUEUED' AND created_at < now() - interval '90 days'").execute(&bg.db).await;
            let _ = sqlx::query("DELETE FROM password_resets WHERE expires_at < now() - interval '7 days'").execute(&bg.db).await;
        }
    });

    // Email queue: send due emails every second, at most one per account every N seconds (Settings).
    {
        let outbox = state.clone();
        tokio::spawn(async move {
            let mut last = std::collections::HashMap::new();
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            loop {
                tick.tick().await;
                if let Err(e) = routes::jobs::run_outbox(&outbox, &mut last).await {
                    tracing::error!(error = %e, "email queue run failed");
                }
            }
        });
    }
    // Email delivery of notifications, every minute, through the no-reply server (SMTP_*).
    if state.cfg.smtp.is_none() {
        tracing::warn!("SMTP_* (no-reply) is not configured: invitations, password resets and notifications cannot be emailed");
    }
    {
        let mail = state.clone();
        tokio::spawn(async move {
            let secs = std::env::var("EMAIL_INTERVAL_SECS").ok().and_then(|v| v.parse().ok()).filter(|v: &u64| *v >= 1).unwrap_or(60);
            let mut tick = tokio::time::interval(Duration::from_secs(secs));
            loop {
                tick.tick().await;
                match routes::jobs::send_pending_emails(&mail).await {
                    Ok(n) if n > 0 => tracing::info!(sent = n, "notification emails"),
                    Ok(_) => {}
                    Err(e) => tracing::error!(error = %e, "notification email run failed"),
                }
            }
        });
    }
    if state.cfg.captcha_disabled {
        tracing::warn!("CAPTCHA_DISABLED=true — only use this for local testing");
    }

    let app = routes::router(state);
    let listener = tokio::net::TcpListener::bind(&bind).await.with_context(|| format!("cannot bind {bind}"))?;
    tracing::info!("Wise Zone portal listening on http://{bind}");
    axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).with_graceful_shutdown(shutdown()).await?;
    Ok(())
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
    tracing::info!("shutting down");
}

async fn create_superuser(db: &sqlx::PgPool, email: &str, name: &str) -> Result<()> {
    let email = email.trim().to_lowercase();
    if !security::valid_email(&email) {
        bail!("invalid email");
    }
    let password = match std::env::var("SUPERUSER_PASSWORD").ok().filter(|p| !p.is_empty()) {
        Some(p) => p,
        None => {
            let p = rpassword::prompt_password("Password (min 8 chars, upper, lower and digit): ")?;
            let c = rpassword::prompt_password("Repeat password: ")?;
            if p != c {
                bail!("passwords do not match");
            }
            p
        }
    };
    if let Some(m) = util::password_problem(&password) {
        bail!("{m}");
    }
    let hash = security::hash_password(password).await?;
    let mut tx = db.begin().await?;
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO users (email, password_hash, full_name) VALUES ($1, $2, $3)
         ON CONFLICT (email) DO UPDATE SET password_hash = EXCLUDED.password_hash, disabled_at = NULL RETURNING id",
    )
    .bind(&email)
    .bind(&hash)
    .bind(name)
    .fetch_one(&mut *tx)
    .await?;
    let is_client: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM customers WHERE user_id = $1)").bind(id).fetch_one(&mut *tx).await?;
    if is_client {
        bail!("{email} belongs to a customer account; use a separate staff email");
    }
    sqlx::query("UPDATE users SET staff_level = 'ADMINISTRATOR', divisions = '{}' WHERE id = $1").bind(id).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM user_roles WHERE user_id = $1").bind(id).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO user_roles (user_id, role) VALUES ($1, 'direktur')").bind(id).execute(&mut *tx).await?;
    util::audit(&mut *tx, None, Some("cli"), "SUPERUSER_CREATED", "user", Some(id), Some(serde_json::json!({ "email": email }))).await?;
    tx.commit().await?;
    println!("Superuser {email} is ready.");
    Ok(())
}
