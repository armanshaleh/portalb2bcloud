//! Verifikasi teknisi lewat QR di WO Colocation. Halaman publik hanya menampilkan data teknisi selama WO masih berjalan.
//! Foto wajah diunggah NOC (bukan teknisinya sendiri) supaya tidak bisa diganti orang yang diperiksa.

use super::shared::serve_file;
use crate::auth::{CurrentUser, Staff};
use crate::error::{html_escape as esc, AppError, AppResult};
use crate::flash::redirect_ok;
use crate::state::AppState;
use crate::util::{audit, read_multipart};
use axum::extract::{Multipart, Path, State};
use axum::http::{header, HeaderName, StatusCode};
use axum::response::{IntoResponse, Response};
use uuid::Uuid;

#[derive(sqlx::FromRow)]
struct Wo {
    id: Uuid,
    wo_number: Option<String>,
    status: String,
    executor: String,
    vendor_name: Option<String>,
    vendor_pic: Option<String>,
    vendor_photo_path: Option<String>,
    scheduled_at: Option<chrono::DateTime<chrono::Utc>>,
    site_address: String,
}

#[derive(sqlx::FromRow)]
pub struct Person {
    /// UUID staf, atau "vendor".
    pub key: String,
    pub name: String,
    pub code: String,
    pub role: String,
    pub photo: Option<String>,
}

/// Link yang dicetak sebagai QR.
pub async fn url(state: &AppState, id: Uuid) -> AppResult<String> {
    let token: String = sqlx::query_scalar("SELECT verify_token FROM work_orders WHERE id = $1").bind(id).fetch_one(&state.db).await?;
    Ok(format!("{}/v/{token}", state.cfg.app_url.trim_end_matches('/')))
}

/// Orang yang ditugaskan: penanggung jawab lebih dulu; WO vendor hanya teknisi vendornya.
pub async fn people(state: &AppState, id: Uuid) -> AppResult<Vec<Person>> {
    let w = load(state, "id::text", &id.to_string()).await?.ok_or(AppError::NotFound)?;
    if w.executor == "VENDOR" {
        return Ok(vec![Person {
            key: "vendor".into(),
            name: w.vendor_pic.unwrap_or_default(),
            code: w.vendor_name.unwrap_or_default(),
            role: "Vendor".into(),
            photo: w.vendor_photo_path,
        }]);
    }
    let mut rows: Vec<Person> = sqlx::query_as(
        "SELECT u.id::text AS key, COALESCE(NULLIF(u.full_name, ''), u.email::text) AS name, COALESCE(u.employee_code, '') AS code, '' AS role, u.photo_path AS photo
         FROM work_order_assignees a JOIN users u ON u.id = a.user_id JOIN work_orders w ON w.id = a.work_order_id
         WHERE a.work_order_id = $1 ORDER BY (u.id = w.lead_id) DESC NULLS LAST, u.full_name, u.email",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    for (i, p) in rows.iter_mut().enumerate() {
        p.role = if i == 0 { "Penanggung jawab".into() } else { "Pendamping".into() };
    }
    Ok(rows)
}

async fn load(state: &AppState, column: &str, value: &str) -> AppResult<Option<Wo>> {
    // `column` selalu konstanta dari berkas ini, bukan masukan pengguna.
    Ok(sqlx::query_as(&format!(
        "SELECT id, wo_number, status, executor, vendor_name, vendor_pic, vendor_photo_path, scheduled_at, site_address FROM work_orders WHERE {column} = $1 AND is_colo"
    ))
    .bind(value)
    .fetch_optional(&state.db)
    .await?)
}

fn active(status: &str) -> bool {
    matches!(status, "ASSIGNED" | "ON_THE_WAY" | "ON_SITE")
}

fn html(status: StatusCode, token: &str, body: String) -> Response {
    let page = format!(
        "<!doctype html><html lang=\"id\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><meta name=\"robots\" content=\"noindex\"><title>Verifikasi Teknisi</title><style>
body{{margin:0;font:15px/1.5 system-ui,sans-serif;background:#eef3fa;color:#14143c}}
.top{{background:#fff;padding:14px 18px;border-bottom:1px solid #dde3ee}}.top img{{height:40px;display:block}}
.w{{max-width:440px;margin:0 auto;padding:16px}}
.st{{border-radius:14px;padding:18px;text-align:center;font-weight:800;font-size:22px;color:#fff;margin-bottom:12px}}.ok{{background:#15803d}}.no{{background:#b91c1c}}
.c{{background:#fff;border-radius:14px;padding:14px 16px;margin-bottom:12px}}h1{{margin:0 0 10px;font-size:15px}}
dl{{display:grid;grid-template-columns:auto 1fr;gap:6px 14px;margin:0}}dt{{color:#6b7089}}dd{{margin:0;text-align:right;font-weight:600;overflow-wrap:anywhere}}
.p{{display:flex;gap:12px;padding:10px 0;border-top:1px solid #eef0f8}}.p i{{display:block;color:#6b7089;font-style:normal;font-size:13px}}
.av{{width:96px;height:120px;flex:none;border-radius:10px;background:#dbe3ef;object-fit:cover;display:flex;align-items:center;justify-content:center;text-align:center;font-size:11px;color:#6b7089}}
.n{{color:#6b7089;font-size:13px;text-align:center}}
</style></head><body><div class=\"top\"><img src=\"/v/{token}/logo\" alt=\"Wise\"></div><main class=\"w\">{body}</main></body></html>"
    );
    (
        status,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (HeaderName::from_static("x-robots-tag"), "noindex"),
        ],
        page,
    )
        .into_response()
}

fn facts(rows: &[(&str, String)]) -> String {
    format!("<div class=\"c\"><dl>{}</dl></div>", rows.iter().map(|(k, v)| format!("<dt>{k}</dt><dd>{}</dd>", esc(v))).collect::<String>())
}

/// Halaman hasil pindai QR (tanpa login).
pub async fn page(State(state): State<AppState>, Path(token): Path<String>) -> AppResult<Response> {
    let s = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
    // Isian telepon bisa berisi beberapa nomor dipisah "/" atau koma; tiap nomor dirapikan sendiri.
    let raw = if s.noc_phone.is_empty() { &s.phone } else { &s.noc_phone };
    let noc = raw.split(['/', ',', ';']).map(str::trim).filter(|n| !n.is_empty()).map(crate::util::pretty_phone).collect::<Vec<_>>().join(" / ");
    let contact = || if noc.is_empty() { String::new() } else { facts(&[("NOC", noc.clone())]) };
    let Some(w) = load(&state, "verify_token", &token).await? else {
        let body = format!("<div class=\"st no\">&#10007; TIDAK DIKENAL</div><p class=\"n\">Kode ini bukan dari kami. Jangan beri akses.</p>{}", contact());
        return Ok(html(StatusCode::NOT_FOUND, "x", body));
    };
    let number = w.wo_number.clone().unwrap_or_default();
    if !active(&w.status) {
        let why = if w.status == "DONE" { "Pekerjaan sudah selesai" } else { "Surat perintah dibatalkan" };
        let body = format!(
            "<div class=\"st no\">&#10007; TIDAK BERLAKU</div>{}<p class=\"n\">Jangan beri akses dengan surat ini. Hubungi NOC kami.</p>{}",
            facts(&[("Nomor WO", number), ("Keterangan", why.into())]),
            contact()
        );
        return Ok(html(StatusCode::OK, &token, body));
    }
    let offset = chrono::FixedOffset::east_opt(state.cfg.tz_offset_hours * 3600).unwrap_or_else(|| chrono::FixedOffset::east_opt(7 * 3600).expect("offset"));
    let when = w.scheduled_at.map(|d| d.with_timezone(&offset).format("%d/%m/%Y, %H:%M").to_string()).unwrap_or_else(|| "-".into());
    let people: String = people(&state, w.id)
        .await?
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let photo = if p.photo.is_some() { format!("<img class=\"av\" src=\"/v/{token}/photo/{i}\" alt=\"Foto {}\">", esc(&p.name)) } else { "<div class=\"av\">Belum ada foto</div>".into() };
            format!("<div class=\"p\">{photo}<div><b>{}</b><br>{}<i>{}</i></div></div>", esc(if p.name.is_empty() { "-" } else { &p.name }), esc(&p.code), esc(&p.role))
        })
        .collect();
    let body = format!(
        "<div class=\"st ok\">&#10003; WO VALID</div>{}<div class=\"c\"><h1>Teknisi yang ditugaskan</h1>{people}</div><p class=\"n\">Cocokkan foto dengan orangnya dan minta KTP.</p>{}",
        facts(&[("Nomor WO", number), ("Jadwal", when), ("Lokasi", w.site_address.replace('\n', ", "))]),
        contact()
    );
    Ok(html(StatusCode::OK, &token, body))
}

pub async fn logo() -> Response {
    let (bytes, _, _) = super::billing_pdf::logo_for(Some("CLOUD"));
    ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "public, max-age=86400")], bytes).into_response()
}

fn mime_of(path: &str) -> &'static str {
    if path.ends_with(".png") { "image/png" } else { "image/jpeg" }
}

/// Foto teknisi di halaman publik; hanya selama WO masih berjalan.
pub async fn public_photo(State(state): State<AppState>, Path((token, n)): Path<(String, usize)>) -> AppResult<Response> {
    let w = load(&state, "verify_token", &token).await?.filter(|w| active(&w.status)).ok_or(AppError::NotFound)?;
    let path = people(&state, w.id).await?.into_iter().nth(n).and_then(|p| p.photo).ok_or(AppError::NotFound)?;
    serve_file(&state, &path, mime_of(&path), "foto", true).await
}

/// Foto yang sama untuk layar staf.
pub async fn staff_photo(State(state): State<AppState>, user: CurrentUser, Path((id, who)): Path<(Uuid, String)>) -> AppResult<Response> {
    if !user.is_staff {
        return Err(AppError::NotFound);
    }
    let assigned: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM work_order_assignees WHERE work_order_id = $1 AND user_id = $2)").bind(id).bind(user.id).fetch_one(&state.db).await?;
    if !(user.caps.noc_manage || assigned) {
        return Err(AppError::NotFound);
    }
    let path = people(&state, id).await?.into_iter().find(|p| p.key == who).and_then(|p| p.photo).ok_or(AppError::NotFound)?;
    serve_file(&state, &path, mime_of(&path), "foto", true).await
}

pub async fn upload_photo(State(state): State<AppState>, Staff(user): Staff, Path((id, who)): Path<(Uuid, String)>, mp: Multipart) -> AppResult<Response> {
    let back = format!("/backend/wo/{id}");
    if !user.caps.noc_manage {
        return Err(AppError::flash(back, "Technician photos are uploaded by the NOC."));
    }
    let person = people(&state, id).await?.into_iter().find(|p| p.key == who).ok_or(AppError::NotFound)?;
    let f = read_multipart(mp, &back).await?;
    let Some(file) = f.files.iter().find(|u| u.field == "photo") else { return Err(AppError::flash(back, "Choose at least one file.")) };
    let stored = match state.storage.save(id, file).await {
        Ok(s) => s,
        Err(m) => return Err(AppError::flash(back, m)),
    };
    if stored.kind.mime() == "application/pdf" {
        state.storage.remove(&stored.path).await;
        return Err(AppError::flash(back, "Photos must be JPG or PNG."));
    }
    // Foto staf menempel ke akunnya dan dipakai lagi di WO berikutnya; foto vendor menempel ke WO ini.
    let res = if who == "vendor" {
        sqlx::query("UPDATE work_orders SET vendor_photo_path = $2 WHERE id = $1").bind(id).bind(&stored.path).execute(&state.db).await
    } else {
        sqlx::query("UPDATE users SET photo_path = $2 WHERE id = $1::uuid").bind(&who).bind(&stored.path).execute(&state.db).await
    };
    if let Err(e) = res {
        state.storage.remove(&stored.path).await;
        return Err(e.into());
    }
    if let Some(old) = person.photo {
        state.storage.remove(&old).await;
    }
    audit(&state.db, Some(user.id), Some(&user.email), "spk.technician_photo", "work_order", Some(id), Some(serde_json::json!({ "name": person.name }))).await?;
    Ok(redirect_ok(&back, "Photo saved."))
}
