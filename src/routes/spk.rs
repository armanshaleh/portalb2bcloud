//! Stage 4b-2 - work orders (SPK). NOC/Manager issue an SPK from a signed Berita Acara and assign it to one or more
//! teknisi, or record that a vendor does the work. Teknisi see only their own SPKs (site and contact, never prices),
//! move them ASSIGNED → ON_THE_WAY → ON_SITE → DONE and upload at least three photos before finishing. For vendor
//! work NOC records the vendor, the photos and the report. Every step is audited and NOC/sales are notified on completion.

use super::billing_pdf::{bi, pdf_response, render_form, FormDoc, FormTable, Letterhead, Signer, SofBlock};
use super::cert_docs;
use super::shared::serve_file;
use crate::auth::{CurrentUser, Staff};
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::i18n;
use crate::render::page;
use crate::state::AppState;
use crate::storage::clean_name;
use crate::util::{audit, len_between, read_multipart, valid_phone};
use axum::extract::{Multipart, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Form;
use chrono::{DateTime, NaiveDate, NaiveTime, TimeZone, Utc};
use minijinja::context;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Photos required before a work order can be closed.
pub const MIN_PHOTOS: i64 = 3;
const MAX_PHOTOS: i64 = 30;

/// (kind, mime, original name, size) of a file stored for a work order.
type SavedFile = (&'static str, &'static str, String, i64);

#[derive(Serialize, sqlx::FromRow, Clone)]
pub struct WorkOrder {
    pub id: Uuid,
    pub wo_number: Option<String>,
    pub ba_id: Option<Uuid>,
    pub ba_number: Option<String>,
    pub customer_id: Uuid,
    pub customer_code: String,
    pub customer_name: String,
    pub executor: String,
    pub vendor_name: Option<String>,
    pub vendor_pic: Option<String>,
    pub vendor_phone: Option<String>,
    pub scheduled_at: Option<DateTime<Utc>>,
    pub site_address: String,
    pub site_pic: String,
    pub site_phone: String,
    pub instructions: Option<String>,
    pub status: String,
    pub report_notes: Option<String>,
    pub device_sn: Option<String>,
    pub device_ip: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub arrived_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub assignees: Option<String>,
    pub photo_count: i64,
}

const WO_SQL: &str = "SELECT w.id, w.wo_number, w.ba_id, s.doc_number AS ba_number, w.customer_id, c.customer_code,
        CASE WHEN c.customer_type::text <> 'ENT' AND NULLIF(c.brand_name, '') IS NOT NULL THEN c.brand_name ELSE COALESCE(c.company_name, c.full_name, c.customer_code) END AS customer_name, w.executor, w.vendor_name, w.vendor_pic, w.vendor_phone,
        w.scheduled_at, w.site_address, w.site_pic, w.site_phone, w.instructions, w.status, w.report_notes, w.device_sn, w.device_ip,
        w.started_at, w.arrived_at, w.completed_at, w.created_at,
        (SELECT string_agg(NULLIF(u.full_name, ''), ', ' ORDER BY u.full_name) FROM work_order_assignees a JOIN users u ON u.id = a.user_id WHERE a.work_order_id = w.id) AS assignees,
        (SELECT count(*) FROM work_order_files f WHERE f.work_order_id = w.id AND f.kind = 'PHOTO') AS photo_count
     FROM work_orders w JOIN customers c ON c.id = w.customer_id LEFT JOIN service_docs s ON s.id = w.ba_id";

#[derive(Serialize, sqlx::FromRow)]
pub struct WoFile {
    pub id: Uuid,
    pub kind: String,
    pub mime: String,
    pub original_name: String,
    pub created_at: DateTime<Utc>,
    pub uploaded_by_name: Option<String>,
    pub item: Option<String>,
}

async fn load(state: &AppState, id: Uuid) -> AppResult<WorkOrder> {
    sqlx::query_as(&format!("{WO_SQL} WHERE w.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or(AppError::NotFound)
}

async fn is_assignee(state: &AppState, id: Uuid, user: Uuid) -> AppResult<bool> {
    Ok(sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM work_order_assignees WHERE work_order_id = $1 AND user_id = $2)").bind(id).bind(user).fetch_one(&state.db).await?)
}

/// NOC and approvers see every work order; anyone else only the ones assigned to them.
async fn load_for(state: &AppState, user: &CurrentUser, id: Uuid) -> AppResult<(WorkOrder, bool)> {
    let wo = load(state, id).await?;
    let assigned = is_assignee(state, id, user.id).await?;
    if !(user.caps.noc_manage || user.caps.approve || assigned) {
        return Err(AppError::NotFound);
    }
    Ok((wo, assigned))
}

pub async fn for_ba(state: &AppState, ba_id: Uuid) -> AppResult<Vec<WorkOrder>> {
    Ok(sqlx::query_as(&format!("{WO_SQL} WHERE w.ba_id = $1 ORDER BY w.created_at")).bind(ba_id).fetch_all(&state.db).await?)
}

/// Enabled Staff accounts in the NOC/Engineering division, for the assignment form.
pub async fn technicians(state: &AppState) -> AppResult<Vec<serde_json::Value>> {
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT u.id, u.full_name, u.email FROM users u
         WHERE u.staff_level = 'STAFF' AND 'NOC' = ANY(u.divisions) AND account_enabled(u.id) ORDER BY u.full_name, u.email",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(rows.into_iter().map(|(id, name, email)| serde_json::json!({ "id": id, "name": if name.is_empty() { email.clone() } else { name }, "email": email })).collect())
}

async fn notify_users(state: &AppState, users: &[Uuid], title: &str, body: &str, link: &str) -> AppResult<()> {
    sqlx::query("INSERT INTO notifications (user_id, title, body, link) SELECT u, $2, $3, $4 FROM unnest($1::uuid[]) AS u").bind(users).bind(title).bind(body).bind(link).execute(&state.db).await?;
    Ok(())
}

async fn notify_roles(state: &AppState, roles: &[&str], title: &str, body: &str, link: &str) -> AppResult<()> {
    let roles: Vec<String> = roles.iter().map(|r| r.to_string()).collect();
    sqlx::query(
        "INSERT INTO notifications (user_id, title, body, link)
         SELECT DISTINCT user_id, $2, $3, $4 FROM user_roles WHERE role::text = ANY($1) AND account_enabled(user_id)",
    )
    .bind(&roles)
    .bind(title)
    .bind(body)
    .bind(link)
    .execute(&state.db)
    .await?;
    Ok(())
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A local (WIB) date and time from the form, stored as UTC.
fn local_datetime(state: &AppState, date: &str, time: &str) -> Option<DateTime<Utc>> {
    let d = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").ok()?;
    let t = if time.trim().is_empty() { NaiveTime::from_hms_opt(9, 0, 0)? } else { NaiveTime::parse_from_str(time.trim(), "%H:%M").ok()? };
    let offset = chrono::FixedOffset::east_opt(state.cfg.tz_offset_hours * 3600)?;
    offset.from_local_datetime(&d.and_time(t)).single().map(|x| x.with_timezone(&Utc))
}

// ───────────── List & view ─────────────

#[derive(Deserialize)]
pub struct ListQuery {
    status: Option<String>,
}

pub async fn list(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Query(q): Query<ListQuery>) -> AppResult<Response> {
    let all = user.caps.noc_manage || user.caps.approve;
    let rows: Vec<WorkOrder> = if all {
        sqlx::query_as(&format!("{WO_SQL} ORDER BY w.created_at DESC LIMIT 500")).fetch_all(&state.db).await?
    } else {
        sqlx::query_as(&format!("{WO_SQL} WHERE EXISTS (SELECT 1 FROM work_order_assignees a WHERE a.work_order_id = w.id AND a.user_id = $1) ORDER BY w.created_at DESC LIMIT 500"))
            .bind(user.id)
            .fetch_all(&state.db)
            .await?
    };
    let status = match q.status.as_deref() {
        Some(s @ ("OPEN" | "DONE" | "CANCELLED" | "ALL")) => s.to_string(),
        _ => "OPEN".to_string(),
    };
    let open = |w: &&WorkOrder| matches!(w.status.as_str(), "ASSIGNED" | "ON_THE_WAY" | "ON_SITE");
    let counts = context! { open => rows.iter().filter(open).count(), done => rows.iter().filter(|w| w.status == "DONE").count(), cancelled => rows.iter().filter(|w| w.status == "CANCELLED").count(), all => rows.len() };
    let orders: Vec<&WorkOrder> = rows
        .iter()
        .filter(|w| match status.as_str() {
            "OPEN" => open(w),
            "ALL" => true,
            s => w.status == s,
        })
        .collect();
    page(&state, &headers, Some(&user), "staff/spk.html", context! { title => "Work Order", subtitle => if all { "Field work by technicians" } else { "Assigned work" }, orders, counts, status, all }).await
}

pub async fn view(State(state): State<AppState>, headers: HeaderMap, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let (wo, assigned) = load_for(&state, &user, id).await?;
    let files: Vec<WoFile> = sqlx::query_as(
        "SELECT f.id, f.kind, f.mime, f.original_name, f.created_at, f.item, NULLIF(u.full_name, '') AS uploaded_by_name
         FROM work_order_files f LEFT JOIN users u ON u.id = f.uploaded_by WHERE f.work_order_id = $1 ORDER BY f.created_at",
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;
    let can_work = can_work(&wo, &user, assigned);
    let title = wo.wo_number.clone().unwrap_or_default();
    let mut wo = wo;
    wo.site_phone = crate::util::pretty_phone(&wo.site_phone);
    let (materials, checklist, coords): (serde_json::Value, Vec<String>, Option<String>) =
        sqlx::query_as("SELECT materials, checklist, site_coords FROM work_orders WHERE id = $1").bind(id).fetch_one(&state.db).await?;
    let subtitle = format!("{} {}, {}", wo.customer_name, wo.customer_code, wo.scheduled_at.map(|d| (d + chrono::Duration::hours(state.cfg.tz_offset_hours as i64)).format("%d/%m/%Y %H:%M").to_string()).unwrap_or_default());
    page(&state, &headers, Some(&user), "staff/spk_view.html", context! { title, subtitle, wo, files, can_work, min_photos => MIN_PHOTOS, materials, checklist, coords, colo => super::wo_colo::view_data(&state, &user, id).await? }).await
}

/// Who may move the work order forward: its teknisi, or NOC (always for vendor work).
fn can_work(wo: &WorkOrder, user: &CurrentUser, assigned: bool) -> bool {
    matches!(wo.status.as_str(), "ASSIGNED" | "ON_THE_WAY" | "ON_SITE") && (user.caps.noc_manage || (wo.executor == "TEKNISI" && assigned))
}

// ───────────── Create ─────────────

#[derive(Deserialize)]
pub struct CreateForm {
    ba_id: Uuid,
    executor: String,
    #[serde(default)]
    technicians: Vec<Uuid>,
    #[serde(default)]
    vendor_name: String,
    #[serde(default)]
    vendor_pic: String,
    #[serde(default)]
    vendor_phone: String,
    #[serde(default)]
    scheduled_date: String,
    #[serde(default)]
    scheduled_time: String,
    #[serde(default)]
    instructions: String,
    /// Satu baris per perangkat/material: "Nama | Jumlah | SN".
    #[serde(default)]
    materials: String,
    /// Satu baris per pekerjaan.
    #[serde(default)]
    checklist: String,
    #[serde(default)]
    site_coords: String,
    #[serde(default)]
    job_type: String,
    #[serde(default)]
    lead: Option<String>,
    #[serde(default)]
    room_row: String,
    #[serde(default)]
    rack: String,
    #[serde(default)]
    rack_side: String,
    #[serde(default)]
    pdu: String,
    #[serde(default)]
    access_type: String,
    #[serde(default)]
    vrouter_os: String,
}

/// "Nama | Jml | SN" per baris → [{name, qty, sn}].
pub fn parse_materials(text: &str) -> Result<serde_json::Value, &'static str> {
    let mut rows = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let name: String = parts[0].chars().take(160).collect();
        if name.is_empty() {
            return Err("Write each device or material as: Name | Qty | SN.");
        }
        let qty: String = parts.get(1).copied().unwrap_or("1").chars().take(20).collect();
        let sn: String = parts.get(2).copied().unwrap_or("").chars().take(80).collect();
        rows.push(serde_json::json!({ "name": name, "qty": if qty.is_empty() { "1".to_string() } else { qty }, "sn": sn }));
    }
    if rows.len() > 30 {
        return Err("A work order holds at most 30 devices or materials.");
    }
    Ok(serde_json::Value::Array(rows))
}

pub fn parse_checklist(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).take(20).map(|l| l.chars().take(200).collect()).collect()
}

pub async fn create(State(state): State<AppState>, Staff(user): Staff, axum_extra::extract::Form(f): axum_extra::extract::Form<CreateForm>) -> AppResult<Response> {
    let back = format!("/backend/docs/{}", f.ba_id);
    if !user.caps.noc_manage {
        return Err(AppError::flash(back, "Work orders are issued by the NOC manager or C Level."));
    }
    let ba: Option<(Uuid, String, serde_json::Value, String)> =
        sqlx::query_as("SELECT customer_id, status, data, COALESCE(doc_number, '') FROM service_docs WHERE id = $1 AND doc_kind IN ('BA', 'FAB')").bind(f.ba_id).fetch_optional(&state.db).await?;
    let Some((customer_id, ba_status, data, ba_number)) = ba else { return Err(AppError::NotFound) };
    if ba_status != "SIGNED" {
        return Err(AppError::flash(back, "Issue the work order once the subscription form is signed."));
    }
    // The work starts once the first instalment (DP or full OTC / project value) is paid; approvers may override (audited).
    let paid = super::docs::first_instalment_paid(&state, f.ba_id).await?;
    if !paid && !user.caps.approve {
        return Err(AppError::flash(back, "Issue the work order once the first invoice (DP or NRC) is paid."));
    }
    if super::docs::project_msa_missing(&state, f.ba_id).await? {
        return Err(AppError::flash(back, "For projects, issue the work order after the MSA is signed."));
    }
    let field = |k: &str| data.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let scheduled = if f.scheduled_date.trim().is_empty() {
        local_datetime(&state, &field("install_date"), &field("install_time"))
    } else {
        Some(local_datetime(&state, &f.scheduled_date, &f.scheduled_time).ok_or_else(|| AppError::flash(&back, "Check the schedule date and time."))?)
    };
    let instructions: String = f.instructions.trim().chars().take(2000).collect();
    let materials = parse_materials(&f.materials).map_err(|m| AppError::flash(&back, m))?;
    let checklist = parse_checklist(&f.checklist);
    let coords: String = f.site_coords.trim().chars().take(60).collect();
    let (vendor_name, vendor_pic, vendor_phone) = (squash(&f.vendor_name), squash(&f.vendor_pic), f.vendor_phone.trim().to_string());
    let mut techs = f.technicians.clone();
    techs.sort();
    techs.dedup();
    match f.executor.as_str() {
        "TEKNISI" => {
            if techs.is_empty() || techs.len() > 10 {
                return Err(AppError::flash(back, "Choose at least one teknisi."));
            }
            let valid: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE id = ANY($1) AND staff_level = 'STAFF' AND 'NOC' = ANY(divisions) AND account_enabled(id)")
                .bind(&techs)
                .fetch_one(&state.db)
                .await?;
            if valid != techs.len() as i64 {
                return Err(AppError::flash(back, "Choose active teknisi accounts only."));
            }
        }
        "VENDOR" => {
            if !len_between(&vendor_name, 2, 120) || vendor_pic.chars().count() > 120 || (!vendor_phone.is_empty() && !valid_phone(&vendor_phone)) {
                return Err(AppError::flash(back, "Fill in the vendor name (and a valid phone number, if any)."));
            }
            for (label, key, value) in [("Vendor name", "company_name", &vendor_name), ("Contact name", "billing_name", &vendor_pic)] {
                crate::util::check_field(label, key, value).map_err(|m| AppError::flash(&back, m))?;
            }
            techs.clear();
        }
        _ => return Err(AppError::BadRequest("executor".into())),
    }
    let vendor = f.executor == "VENDOR";
    // Colocation: checklist baku, data bawaan produk, dan satu baris perangkat per unit yang dipesan.
    let colo = super::wo_colo::product_defaults(&state, f.ba_id).await?;
    let checklist = if colo.is_some() { super::wo_colo::checklist(super::wo_colo::JOB_TYPES.iter().map(|j| j.0).find(|j| *j == f.job_type).unwrap_or("Aktivasi baru"), &f.access_type) } else { checklist };
    let job = colo.as_ref().map(|_| super::wo_colo::JOB_TYPES.iter().map(|j| j.0).find(|j| *j == f.job_type).unwrap_or("Aktivasi baru"));
    let lead = f.lead.as_deref().and_then(|l| Uuid::parse_str(l).ok()).filter(|l| techs.contains(l)).or_else(|| techs.first().copied());
    let info = colo.as_ref().map(|(_, location, power)| {
        let clip = |v: &str| v.trim().chars().take(120).collect::<String>();
        let power = if power.is_empty() { String::new() } else { format!("{} A", power.trim_end_matches('0').trim_end_matches('.')) };
        serde_json::json!({ "location": location, "power": power, "room_row": clip(&f.room_row), "rack": clip(&f.rack), "rack_side": clip(&f.rack_side), "pdu": clip(&f.pdu),
            "access_type": if f.access_type == "VROUTER" { "VROUTER" } else { "P2P" }, "vrouter_os": clip(&f.vrouter_os) })
    });
    let mut tx = state.db.begin().await?;
    let (id, number): (Uuid, String) = sqlx::query_as(
        "INSERT INTO work_orders (ba_id, customer_id, executor, vendor_name, vendor_pic, vendor_phone, scheduled_at, site_address, site_pic, site_phone, instructions, created_by, materials, checklist, site_coords)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15) RETURNING id, wo_number",
    )
    .bind(f.ba_id)
    .bind(customer_id)
    .bind(&f.executor)
    .bind(vendor.then_some(&vendor_name))
    .bind(vendor.then_some(&vendor_pic).filter(|s| !s.is_empty()))
    .bind(vendor.then_some(&vendor_phone).filter(|s| !s.is_empty()))
    .bind(scheduled)
    .bind(Some(field("install_address")).filter(|a| !a.is_empty()).unwrap_or_else(|| "Data Center Wise Cloud".into()))
    .bind(field("site_pic"))
    .bind(field("site_phone"))
    .bind(Some(&instructions).filter(|s| !s.is_empty()))
    .bind(user.id)
    .bind(&materials)
    .bind(&checklist)
    .bind(Some(&coords).filter(|s| !s.is_empty()))
    .fetch_one(&mut *tx)
    .await?;
    if let Some(info) = &info {
        sqlx::query("UPDATE work_orders SET is_colo = true, job_type = $2, colo = $3, lead_id = $4, site_address = COALESCE(NULLIF($3->>'location', ''), site_address) WHERE id = $1").bind(id).bind(job).bind(info).bind(lead).execute(&mut *tx).await?;
    }
    for t in &techs {
        sqlx::query("INSERT INTO work_order_assignees (work_order_id, user_id) VALUES ($1, $2)").bind(id).bind(t).execute(&mut *tx).await?;
    }
    audit(&mut *tx, Some(user.id), Some(&user.email), "spk.created", "work_order", Some(id), Some(serde_json::json!({ "number": number, "ba": ba_number, "executor": f.executor, "technicians": techs, "vendor": vendor.then_some(&vendor_name), "before_payment": !paid })))
        .await?;
    tx.commit().await?;
    for _ in 0..colo.as_ref().map(|c| c.0).unwrap_or(0) {
        super::wo_colo::insert_device(&state, id).await?;
    }
    // Termin kedua (30%) proyek dan Partnership terbit saat SPK dibuat.
    if let Err(e) = super::docs::on_work_order_issued(&state, f.ba_id, (user.id, &user.email)).await {
        tracing::error!(error = %e, "could not draft the work order instalment");
    }
    if !techs.is_empty() {
        notify_users(&state, &techs, "New work order", &format!("{number}, {}", field("install_address").lines().next().unwrap_or_default()), &format!("/backend/wo/{id}")).await?;
    }
    Ok(redirect_ok(&format!("/backend/wo/{id}"), "Work order issued."))
}

// ───────────── Field work ─────────────

#[derive(Deserialize)]
pub struct StatusForm {
    action: String,
}

pub async fn advance(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<StatusForm>) -> AppResult<Response> {
    let back = format!("/backend/wo/{id}");
    let (wo, assigned) = load_for(&state, &user, id).await?;
    if !can_work(&wo, &user, assigned) {
        return Err(AppError::flash(back, "You cannot update this work order."));
    }
    let vendor = wo.executor == "VENDOR";
    let (from, sql, msg): (&[&str], &str, &str) = match f.action.as_str() {
        "start" if !vendor => (&["ASSIGNED"], "UPDATE work_orders SET status = 'ON_THE_WAY', started_at = now() WHERE id = $1 AND status = ANY($2)", "On the way."),
        "arrive" if !vendor => (&["ON_THE_WAY"], "UPDATE work_orders SET status = 'ON_SITE', arrived_at = now() WHERE id = $1 AND status = ANY($2)", "Arrived on site."),
        "done" => {
            // WO Colocation memakai foto per butir daftar periksa (lihat blocker).
            if wo.photo_count < MIN_PHOTOS && !sqlx::query_scalar::<_, bool>("SELECT is_colo FROM work_orders WHERE id = $1").bind(id).fetch_one(&state.db).await? {
                return Err(AppError::flash(back, "Upload at least 3 photos of the work first."));
            }
            if let Some(m) = super::wo_colo::blocker(&state, id).await? {
                return Err(AppError::flash(back, m));
            }
            (
                if vendor { &["ASSIGNED", "ON_THE_WAY", "ON_SITE"] } else { &["ON_SITE"] },
                "UPDATE work_orders SET status = 'DONE', completed_at = now(), completed_by = $3 WHERE id = $1 AND status = ANY($2)",
                "Work order completed.",
            )
        }
        _ => return Err(AppError::flash(back, "This step is not available.")),
    };
    let from: Vec<String> = from.iter().map(|s| s.to_string()).collect();
    // Versi Terbit dibekukan sebelum pekerjaan mengubah datanya.
    freeze_issued(&state, &user, id).await?;
    let res = sqlx::query(sql).bind(id).bind(&from).bind(user.id).execute(&state.db).await?;
    if res.rows_affected() != 1 {
        return Err(AppError::flash(back, "The work order changed; refresh and try again."));
    }
    audit(&state.db, Some(user.id), Some(&user.email), &format!("spk.{}", f.action), "work_order", Some(id), None).await?;
    if f.action == "done" {
        if let Some(ba) = wo.ba_id {
            let mut fresh = load(&state, id).await?;
            if let Some((sn, ip)) = super::wo_colo::summary_sn_ip(&state, id).await? {
                sqlx::query("UPDATE work_orders SET device_sn = NULLIF($2, ''), device_ip = NULLIF($3, '') WHERE id = $1").bind(id).bind(&sn).bind(&ip).execute(&state.db).await?;
                (fresh.device_sn, fresh.device_ip) = (Some(sn), Some(ip));
            }
            super::docs::ensure_baa(&state, ba, fresh.device_sn.clone(), fresh.device_ip.clone(), (user.id, &user.email)).await?;
        }
        let number = wo.wo_number.clone().unwrap_or_default();
        notify_roles(&state, &["direktur", "cto", "manager"], "Work order completed", &format!("{number}, {}", wo.customer_name), &back).await?;
    }
    Ok(redirect_ok(&back, msg))
}

#[derive(Deserialize)]
pub struct ReportForm {
    #[serde(default)]
    report_notes: String,
    #[serde(default)]
    device_sn: String,
    #[serde(default)]
    device_ip: String,
}

pub async fn report(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<ReportForm>) -> AppResult<Response> {
    let back = format!("/backend/wo/{id}");
    let (wo, assigned) = load_for(&state, &user, id).await?;
    if !can_work(&wo, &user, assigned) {
        return Err(AppError::flash(back, "You cannot update this work order."));
    }
    let notes: String = f.report_notes.trim().chars().take(4000).collect();
    let sn = squash(&f.device_sn);
    let ip = f.device_ip.trim().to_string();
    if sn.chars().count() > 200 || ip.chars().count() > 200 {
        return Err(AppError::flash(back, "Some fields are too long."));
    }
    sqlx::query("UPDATE work_orders SET report_notes = NULLIF($2, ''), device_sn = NULLIF($3, ''), device_ip = NULLIF($4, '') WHERE id = $1")
        .bind(id)
        .bind(&notes)
        .bind(&sn)
        .bind(&ip)
        .execute(&state.db)
        .await?;
    audit(&state.db, Some(user.id), Some(&user.email), "spk.report", "work_order", Some(id), Some(serde_json::json!({ "device_sn": sn, "device_ip": ip }))).await?;
    Ok(redirect_ok(&back, "Report saved."))
}

/// Photos (JPG/PNG, several at once) and an optional report file (PDF or image).
pub async fn upload(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, mp: Multipart) -> AppResult<Response> {
    let back = format!("/backend/wo/{id}");
    let (wo, assigned) = load_for(&state, &user, id).await?;
    if !can_work(&wo, &user, assigned) {
        return Err(AppError::flash(back, "You cannot update this work order."));
    }
    let f = read_multipart(mp, &back).await?;
    let photos: Vec<_> = f.files.iter().filter(|u| u.field == "photos").collect();
    let reports: Vec<_> = f.files.iter().filter(|u| u.field == "report").collect();
    if photos.is_empty() && reports.is_empty() {
        return Err(AppError::flash(back, "Choose at least one file."));
    }
    if photos.len() > 10 {
        return Err(AppError::flash(back, "Upload at most 10 photos at a time."));
    }
    if wo.photo_count + photos.len() as i64 > MAX_PHOTOS {
        return Err(AppError::flash(back, "A work order holds at most 30 photos."));
    }
    // Foto dari tombol di baris checklist membawa nama butirnya.
    let item = f.fields.get("item").filter(|s| !s.is_empty()).cloned();
    if let Some(i) = &item {
        let known: bool = sqlx::query_scalar("SELECT $2 = ANY(checklist) FROM work_orders WHERE id = $1").bind(id).bind(i).fetch_one(&state.db).await?;
        if !known {
            return Err(AppError::flash(back, "That checklist item is not on this work order."));
        }
    }
    let mut saved: Vec<(String, SavedFile)> = Vec::new();
    for (kind, list) in [("PHOTO", &photos), ("REPORT", &reports)] {
        for u in list.iter() {
            let stored = match state.storage.save(id, u).await {
                Ok(s) => s,
                Err(m) => {
                    for (p, _) in &saved {
                        state.storage.remove(p).await;
                    }
                    return Err(AppError::flash(back, m));
                }
            };
            if kind == "PHOTO" && stored.kind.mime() == "application/pdf" {
                state.storage.remove(&stored.path).await;
                for (p, _) in &saved {
                    state.storage.remove(p).await;
                }
                return Err(AppError::flash(back, "Photos must be JPG or PNG."));
            }
            saved.push((stored.path.clone(), (kind, stored.kind.mime(), clean_name(&u.file_name), stored.size)));
        }
    }
    let mut tx = state.db.begin().await?;
    for (path, (kind, mime, name, size)) in &saved {
        sqlx::query("INSERT INTO work_order_files (work_order_id, kind, path, mime, original_name, size, uploaded_by, item) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id)
            .bind(kind)
            .bind(path)
            .bind(mime)
            .bind(name)
            .bind(size)
            .bind(user.id)
            .bind(item.as_deref().filter(|_| *kind == "PHOTO"))
            .execute(&mut *tx)
            .await?;
    }
    audit(&mut *tx, Some(user.id), Some(&user.email), "spk.upload", "work_order", Some(id), Some(serde_json::json!({ "photos": photos.len(), "reports": reports.len() }))).await?;
    tx.commit().await?;
    Ok(redirect_ok(&back, "Files uploaded."))
}

pub async fn cancel(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let back = format!("/backend/wo/{id}");
    if !user.caps.noc_manage {
        return Err(AppError::flash(back, "Work orders are cancelled by the NOC manager or C Level."));
    }
    let res = sqlx::query("UPDATE work_orders SET status = 'CANCELLED' WHERE id = $1 AND status NOT IN ('DONE', 'CANCELLED')").bind(id).execute(&state.db).await?;
    if res.rows_affected() != 1 {
        return Err(AppError::flash(back, "Completed or cancelled work orders cannot be cancelled."));
    }
    audit(&state.db, Some(user.id), Some(&user.email), "spk.cancelled", "work_order", Some(id), None).await?;
    Ok(redirect_ok(&back, "Work order cancelled."))
}

// ───────────── Files ─────────────

pub async fn file(State(state): State<AppState>, user: CurrentUser, Path((id, fid)): Path<(Uuid, Uuid)>) -> AppResult<Response> {
    if !user.is_staff {
        return Err(AppError::NotFound);
    }
    load_for(&state, &user, id).await?;
    let row: Option<(String, String, String)> =
        sqlx::query_as("SELECT path, mime, original_name FROM work_order_files WHERE id = $1 AND work_order_id = $2").bind(fid).bind(id).fetch_optional(&state.db).await?;
    let (path, mime, name) = row.ok_or(AppError::NotFound)?;
    serve_file(&state, &path, &mime, &name, true).await
}

#[derive(Deserialize)]
pub struct PdfQuery {
    v: Option<String>,
}

/// Menyimpan PDF Terbit sekali, saat WO Colocation mulai dikerjakan.
async fn freeze_issued(state: &AppState, user: &CurrentUser, id: Uuid) -> AppResult<()> {
    let need: bool = sqlx::query_scalar("SELECT is_colo AND issued_pdf IS NULL AND status <> 'DONE' FROM work_orders WHERE id = $1").bind(id).fetch_one(&state.db).await?;
    if need {
        let (bytes, _) = render_pdf(state, user, id).await?;
        sqlx::query("UPDATE work_orders SET issued_pdf = $2 WHERE id = $1 AND issued_pdf IS NULL").bind(id).bind(bytes).execute(&state.db).await?;
    }
    Ok(())
}

pub async fn pdf(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>, Query(q): Query<PdfQuery>) -> AppResult<Response> {
    if !user.is_staff {
        return Err(AppError::NotFound);
    }
    load_for(&state, &user, id).await?;
    if q.v.as_deref() == Some("issued") {
        let saved: Option<Vec<u8>> = sqlx::query_scalar("SELECT issued_pdf FROM work_orders WHERE id = $1").bind(id).fetch_one(&state.db).await?;
        if let Some(bytes) = saved {
            return Ok(pdf_response(bytes, "work-order-terbit"));
        }
    }
    let (bytes, name) = render_pdf(&state, &user, id).await?;
    Ok(pdf_response(bytes, &name))
}

async fn render_pdf(state: &AppState, user: &CurrentUser, id: Uuid) -> AppResult<(Vec<u8>, String)> {
    let wo = load(state, id).await?;
    let lang = user.language.clone();
    let t = |s: &str| bi(&i18n::tr_in("id", s), s);
    let offset = chrono::FixedOffset::east_opt(state.cfg.tz_offset_hours * 3600).unwrap_or_else(|| chrono::FixedOffset::east_opt(7 * 3600).expect("offset"));
    let when = wo.scheduled_at.map(|d| d.with_timezone(&offset).format("%d/%m/%Y %H:%M WIB").to_string()).unwrap_or_else(|| "-".into());
    let executor = if wo.executor == "VENDOR" {
        [wo.vendor_name.clone(), wo.vendor_pic.clone(), wo.vendor_phone.clone()].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
    } else {
        wo.assignees.clone().unwrap_or_default()
    };
    // Kanvas "SURAT PERINTAH KERJA": Kepada + Lini/Jadwal, data kerja, perangkat + SN, checklist, jam, TTD Teknisi + PIC Lokasi.
    let extra: (serde_json::Value, Vec<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT w.materials, w.checklist, w.site_coords, c.address, c.npwp_number, s.service_line::text,
                (SELECT string_agg(DISTINCT sd.doc_number, ', ') FROM service_docs sd WHERE sd.doc_kind = 'FAB' AND sd.id = COALESCE(s.parent_id, s.id)),
                q.doc_number
         FROM work_orders w JOIN customers c ON c.id = w.customer_id LEFT JOIN service_docs s ON s.id = w.ba_id
         LEFT JOIN billing_documents q ON q.id = s.quotation_id WHERE w.id = $1",
    )
    .bind(id)
    .fetch_one(&state.db)
    .await?;
    let (materials, checklist, coords, _address, _npwp, line, sof_no, quo_no) = extra;
    let schedule_text = when.replace(" WIB", "").replacen(' ', ", ", 1);
    let line_name = match line.as_deref() {
        Some("CLOUD") => "Wise Cloud",
        Some("MANAGED") => "Wise Managed",
        _ => "Wise Network",
    };
    // Perorangan (tanpa NPWP): tanpa nama PT, penjualnya Direktur.
    let company = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
    let (ent, customer_code, qid): (bool, String, Option<Uuid>) = sqlx::query_as(
        "SELECT c.customer_type = 'ENT', c.customer_code, s.quotation_id FROM work_orders w JOIN customers c ON c.id = w.customer_id LEFT JOIN service_docs s ON s.id = w.ba_id WHERE w.id = $1",
    )
    .bind(id)
    .fetch_one(&state.db)
    .await?;
    let services: Option<String> = sqlx::query_scalar("SELECT string_agg(description, ', ' ORDER BY sort_order) FROM billing_items WHERE document_id = $1 AND line_kind <> 'OTC'").bind(qid).fetch_one(&state.db).await?;
    let sof_text = sof_no.clone().unwrap_or_default();
    let services_text = services.clone().unwrap_or_default();
    let vendor = wo.executor == "VENDOR";
    let lead_name: Option<String> = sqlx::query_scalar("SELECT NULLIF(u.full_name, '') FROM work_orders w JOIN users u ON u.id = w.lead_id WHERE w.id = $1").bind(id).fetch_optional(&state.db).await?.flatten();
    let executor_org = if vendor { wo.vendor_name.clone().unwrap_or_default() } else { company.seller_name(ent) };
    let executor_name = if vendor { wo.vendor_pic.clone().unwrap_or_default() } else { lead_name.unwrap_or_else(|| executor.split(", ").next().unwrap_or_default().to_string()) };
    let executor_role = if vendor { t("Vendor") } else { t("Field technician") };
    let clock = |d: Option<chrono::DateTime<chrono::Utc>>| d.map(|d| d.with_timezone(&offset).format("%d/%m/%Y %H:%M WIB").to_string());
    let location = wo.site_address.replace('\n', ", ");
    let pic = [wo.site_pic.clone(), crate::util::pretty_phone(&wo.site_phone)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");

    // Susunan sama dengan SOF/SAC/SHC: ringkasan, 1 para pihak, 2 referensi, 3 data layanan, lalu bagian SPK.
    let mut b: Vec<SofBlock> = vec![
        SofBlock::Bar(format!("1. {}", t("Customer data")), None),
        SofBlock::Wide(vec![
            (if ent { t("Company") } else { t("Name") }, wo.customer_name.clone()),
            (t("Site contact"), pic.clone()),
        ]),
        SofBlock::Bar(format!("2. {}", t("References")), None),
        SofBlock::Kv(vec![(t("Quotation"), quo_no.unwrap_or_else(|| "-".into())), (t("Subscription form"), sof_no.unwrap_or_else(|| "-".into()))]),
        SofBlock::Bar(format!("3. {}", t("Service details")), None),
        SofBlock::Wide(vec![(t("Service"), services.unwrap_or_else(|| "-".into())), (t("Location"), location)]),
    ];
    let mut tasks = vec![
        (if vendor { t("Vendor") } else { bi("Teknisi", "Technician") }, executor.clone()),
        (t("Start time"), clock(wo.arrived_at.or(wo.started_at)).unwrap_or_else(|| "........ : ........ WIB".into())),
        (t("Finish time"), clock(wo.completed_at).unwrap_or_else(|| "........ : ........ WIB".into())),
    ];
    if let Some(c) = coords.filter(|c| !c.is_empty()) {
        tasks.push((t("Coordinates"), c));
    }
    b.push(SofBlock::Bar(format!("4. {}", t("Technician tasks")), None));
    b.push(SofBlock::Kv(tasks));
    if let Some(i) = wo.instructions.clone().filter(|s| !s.is_empty()) {
        b.push(SofBlock::Wide(vec![(t("Instructions"), i.replace('\n', " "))]));
    }
    let mut n = 4;
    let mat_rows: Vec<Vec<String>> = materials
        .as_array()
        .map(|a| a.iter().map(|m| ["name", "qty", "sn"].iter().map(|k| m.get(*k).and_then(|v| v.as_str()).unwrap_or_default().to_string()).collect()).collect())
        .unwrap_or_default();
    if !mat_rows.is_empty() {
        n += 1;
        b.push(SofBlock::Bar(format!("{n}. {}", t("Devices / materials")), None));
        b.push(SofBlock::Table(FormTable { title: None, cols: vec![(t("Devices / materials"), 0.0, false), (t("Qty"), 22.0, true), ("SN".into(), 48.0, false)], rows: mat_rows }));
    }
    n += 1;
    b.push(SofBlock::Bar(format!("{n}. {}", t("Checklist & results")), None));
    let done = wo.status == "DONE";
    let checklist = if checklist.is_empty() {
        vec![t("Install and terminate the device"), t("Test the service with the site contact"), t("Tidy and label the cabling"), t("Take photos and upload the report")]
    } else {
        checklist
    };
    b.push(SofBlock::CheckCols(checklist.into_iter().map(|c| (c, done)).collect()));
    // Belum selesai: isian kosong untuk ditulis teknisi di lokasi.
    let blank = "........................................".to_string();
    let filled = |v: Option<String>| v.filter(|s| !s.is_empty()).unwrap_or_else(|| blank.clone());
    let mut result = vec![(t("Device serial number"), filled(wo.device_sn.clone())), (t("Device IP"), filled(wo.device_ip.clone()))];
    if wo.photo_count > 0 {
        result.push((t("Photos"), wo.photo_count.to_string()));
    }
    b.push(SofBlock::Kv(result));
    b.push(SofBlock::Wide(vec![(t("Report:"), filled(wo.report_notes.clone()))]));
    b.push(SofBlock::Signatures);
    let manager = cert_docs::account_manager(state, "work_orders", wo.id).await?;
    // Pemberi perintah = manager yang membuat WO.
    // Pemberi tugas adalah Manager: pembuat WO bila ia Manager, kalau bukan Manager NOC. Tanpa Manager aktif, pembuat WO.
    let issuer: Option<(String, String, String, String, Vec<String>)> = sqlx::query_as(
        "SELECT COALESCE(NULLIF(u.full_name, ''), u.email), u.staff_level::text, COALESCE(u.employee_code, ''), u.email::text, u.divisions::text[]
         FROM users u, work_orders w
         WHERE w.id = $1 AND u.disabled_at IS NULL
           AND ((u.staff_level = 'MANAGER' AND (u.id = w.created_by OR 'NOC' = ANY(u.divisions::text[]))) OR (u.id = w.created_by AND u.staff_level <> 'STAFF'))
         ORDER BY (u.staff_level = 'MANAGER') DESC, (u.id = w.created_by) DESC, u.full_name LIMIT 1",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let (issuer_name, issuer_role, issuer_code, issuer_email) = match issuer {
        Some((name, level, code, email, divisions)) => {
            let role = match level.as_str() {
                "ADMINISTRATOR" => bi("Direktur", "Director"),
                "C_LEVEL" => "C Level".to_string(),
                _ if divisions.iter().any(|d| d == "NOC") => "Manager NOC".to_string(),
                _ => "Manager".to_string(),
            };
            (name, role, code, email)
        }
        None => (String::new(), "Manager".to_string(), String::new(), String::new()),
    };
    let mut fdoc = FormDoc {
        bilingual: true,
        title: "WORK ORDER".into(),
        number: wo.wo_number.clone().unwrap_or_default(),
        line: line.clone().or_else(|| Some("NETWORK".into())),
        email: Some(head_email_legal(state).await?),
        issue_date: wo.created_at.with_timezone(&offset).date_naive(),
        summary: cert_docs::summary(&customer_code, line_name, (t("Schedule"), when.replace(" WIB", "").replacen(' ', ", ", 1)), manager),
        blocks: b,
        signers: vec![
            Signer { caption: t("Issued by,"), org: company.seller_name(ent), name: issuer_name.clone(), role: issuer_role.clone(), stamp: false, note: None, image: None },
            Signer { caption: t("Received by,"), org: executor_org, name: executor_name, role: executor_role, stamp: false, note: None, image: None },
        ],
        ..Default::default()
    };
    let is_colo: bool = sqlx::query_scalar("SELECT is_colo FROM work_orders WHERE id = $1").bind(id).fetch_one(&state.db).await?;
    if is_colo {
        let ctx = super::wo_colo::PdfContext {
            manager: [issuer_name, issuer_role, issuer_code, issuer_email],
            customer: wo.customer_name.clone(),
            pic: wo.site_pic.clone(),
            pic_phone: crate::util::pretty_phone(&wo.site_phone),
            sof_no: sof_text,
            service: services_text,
            schedule: schedule_text,
            instructions: wo.instructions.clone().unwrap_or_default(),
            report: wo.report_notes.clone().unwrap_or_default(),
            started: clock(wo.arrived_at.or(wo.started_at)).unwrap_or_default(),
            finished: clock(wo.completed_at).unwrap_or_default(),
        };
        let shots = if done { photos(state, id).await? } else { Vec::new() };
        super::wo_colo::fill_pdf(state, id, done, ctx, shots, &mut fdoc).await?;
        fdoc.qr = Some(super::wo_verify::url(state, id).await?);
    }
    let head = Letterhead::load(&state.db, &state.cfg).await?;
    let lang2 = lang.clone();
    let bytes = tokio::task::spawn_blocking(move || render_form(&fdoc, &head, &lang2)).await.map_err(|e| anyhow::anyhow!(e))?.map_err(|e| anyhow::anyhow!("pdf: {e}"))?;
    let name = super::billing_pdf::pdf_file_name(wo.wo_number.as_deref(), "spk", &wo.customer_name);
    Ok((bytes, name))
}

/// Foto SPK untuk lampiran halaman Selesai, diperkecil agar PDF tetap ringan.
async fn photos(state: &AppState, id: Uuid) -> AppResult<Vec<(String, crate::signature::SigImage)>> {
    let files: Vec<(String, String, DateTime<Utc>)> =
        sqlx::query_as("SELECT path, COALESCE(item, original_name), created_at FROM work_order_files WHERE work_order_id = $1 AND kind = 'PHOTO' ORDER BY created_at LIMIT 30").bind(id).fetch_all(&state.db).await?;
    let mut out = Vec::new();
    for (path, name, at) in files {
        let Ok(bytes) = state.storage.read(&path).await else { continue };
        let img = tokio::task::spawn_blocking(move || {
            image::load_from_memory(&bytes).ok().map(|i| {
                let i = i.thumbnail(700, 700).to_rgb8();
                crate::signature::SigImage { width: i.width() as usize, height: i.height() as usize, rgb: i.into_raw() }
            })
        })
        .await
        .map_err(|e| anyhow::anyhow!(e))?;
        if let Some(img) = img {
            let day = (at + chrono::Duration::hours(state.cfg.tz_offset_hours as i64)).format("%d/%m/%Y");
            out.push((format!("{name}, {day}"), img));
        }
    }
    Ok(out)
}

/// Email kop dokumen layanan (SOF/WO/SAC/SHC/MSA) = Legal; kosong → no-reply.
pub async fn head_email_legal(state: &AppState) -> AppResult<String> {
    let s = crate::settings::CompanySettings::load(&state.db, &state.cfg).await?;
    Ok(s.legal_email())
}
