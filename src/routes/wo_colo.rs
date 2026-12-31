//! Work Order Colocation. NOC mengisi data akses dan jaringan, teknisi mengisi perangkat, checklist dan foto.
//! PDF "Terbit" dibekukan saat teknisi mulai; setelah selesai PDF berstatus "Selesai" dengan lampiran datek dan foto.
//! Password tidak pernah dicetak; disimpan terenkripsi dan setiap pembukaan dicatat di log audit.

use super::billing_pdf::{bi, FormDoc, FormTable, SofBlock};
use crate::auth::{CurrentUser, Staff};
use crate::error::{AppError, AppResult};
use crate::flash::redirect_ok;
use crate::settings::{open_secret, seal_secret};
use crate::signature::SigImage;
use crate::state::AppState;
use crate::util::audit;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use axum::{Form, Json};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use uuid::Uuid;

pub const JOB_TYPES: [(&str, &str); 8] = [
    ("Aktivasi baru", "New activation"),
    ("Penambahan perangkat", "Add device"),
    ("Pencabutan perangkat", "Remove device"),
    ("Upgrade", "Upgrade"),
    ("Downgrade", "Downgrade"),
    ("Relokasi", "Relocation"),
    ("Gangguan / perbaikan", "Fault / repair"),
    ("Berhenti layanan", "Service termination"),
];

pub const CHECKLIST: [&str; 9] = [
    "Terima dan cek kondisi perangkat",
    "Pasang di posisi U sesuai data",
    "Sambung daya ke PDU",
    "Sambung port akses dan BMC",
    "Atur IP P2P dan BMC",
    "Cetak dan tempel label",
    "Uji ping dan kecepatan",
    "Rapikan kabel",
    "Foto perangkat dan label terpasang",
];

/// Isian tingkat WO yang boleh diubah dari layar (selain login).
const WO_KEYS: [&str; 18] = [
    "location", "room_row", "rack", "rack_side", "pdu", "power", "access_type", "vrouter_os", "vr_license", "sw_access", "sw_bmc", "bmc_vlan", "bmc_gateway", "ipv6", "dns", "bandwidth", "vr_ip", "usage",
];

const DEVICE_KEYS: [&str; 14] = ["kind", "kind_other", "name", "brand", "serial", "u_pos", "power", "pdu_outlet", "port", "vlan", "ip", "gateway", "bmc_port", "bmc_ip"];

fn clip(s: &str, n: usize) -> String {
    s.trim().chars().take(n).collect()
}

fn text(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string()
}

/// Perangkat awal dan data bawaan produk untuk pesanan Colocation; `None` bila pesanan bukan Colocation.
pub async fn product_defaults(state: &AppState, doc_id: Uuid) -> AppResult<Option<(i64, String, String)>> {
    let rows: Vec<(f64, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT i.quantity::float8, p.uom, p.location, p.power_amp::text
         FROM service_docs s JOIN billing_items i ON i.document_id = s.quotation_id
         JOIN LATERAL (SELECT uom, location, power_amp FROM products p WHERE p.category::text = 'COLOCATION'
                       AND lower(p.name) = lower(regexp_replace(i.description, ' - Termin .*$', '')) ORDER BY p.is_active DESC LIMIT 1) p ON true
         WHERE s.id = $1 AND i.line_kind <> 'OTC' ORDER BY i.sort_order",
    )
    .bind(doc_id)
    .fetch_all(&state.db)
    .await?;
    let Some(first) = rows.first() else { return Ok(None) };
    // Rak penuh: perangkat ditambahkan sendiri; per U: satu baris per unit yang dipesan.
    let count = rows.iter().filter(|r| !r.1.as_deref().unwrap_or_default().eq_ignore_ascii_case("rack")).map(|r| r.0.round() as i64).sum::<i64>().clamp(0, 20);
    Ok(Some((count, first.2.clone().unwrap_or_default(), first.3.clone().unwrap_or_default())))
}

#[derive(sqlx::FromRow)]
struct Row {
    customer_code: String,
    status: String,
    executor: String,
    vendor_name: Option<String>,
    vendor_pic: Option<String>,
    vendor_phone: Option<String>,
    is_colo: bool,
    job_type: Option<String>,
    colo: Value,
    secrets: Value,
    lead_id: Option<Uuid>,
    checked: Vec<String>,
    checklist: Vec<String>,
}

async fn row(state: &AppState, id: Uuid) -> AppResult<Row> {
    sqlx::query_as(
        "SELECT c.customer_code, w.status, w.executor, w.vendor_name, w.vendor_pic, w.vendor_phone,
                w.is_colo, w.job_type, w.colo, w.secrets, w.lead_id, w.checked, w.checklist
         FROM work_orders w JOIN customers c ON c.id = w.customer_id WHERE w.id = $1",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::NotFound)
}

#[derive(sqlx::FromRow)]
pub struct Device {
    pub id: Uuid,
    pub no: i32,
    pub data: Value,
    pub bmc_temp_enc: Option<String>,
    pub bmc_pass_enc: Option<String>,
}

pub async fn devices(state: &AppState, wo: Uuid) -> AppResult<Vec<Device>> {
    Ok(sqlx::query_as("SELECT id, no, data, bmc_temp_enc, bmc_pass_enc FROM wo_devices WHERE work_order_id = $1 ORDER BY no").bind(wo).fetch_all(&state.db).await?)
}

/// (nama, ID karyawan, No. HP, peran): penanggung jawab lebih dulu; vendor memakai isian NOC.
async fn team(state: &AppState, id: Uuid, w: &Row) -> AppResult<Vec<[String; 4]>> {
    if w.executor == "VENDOR" {
        let name = [w.vendor_pic.clone().unwrap_or_default(), w.vendor_name.clone().unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        return Ok(vec![[name, "Vendor".into(), crate::util::pretty_phone(w.vendor_phone.as_deref().unwrap_or_default()), "Penanggung jawab".into()]]);
    }
    let rows: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT u.id, COALESCE(NULLIF(u.full_name, ''), u.email), COALESCE(u.employee_code, ''), COALESCE(u.phone, '')
         FROM work_order_assignees a JOIN users u ON u.id = a.user_id WHERE a.work_order_id = $1 ORDER BY (u.id = $2) DESC NULLS LAST, u.full_name, u.email",
    )
    .bind(id)
    .bind(w.lead_id)
    .fetch_all(&state.db)
    .await?;
    Ok(rows.into_iter().enumerate().map(|(i, r)| [r.1, r.2, crate::util::pretty_phone(&r.3), if i == 0 { "Penanggung jawab".into() } else { "Pendamping".into() }]).collect())
}

/// Data layar WO Colocation; password tidak pernah ikut, hanya tanda sudah terisi.
pub async fn view_data(state: &AppState, user: &CurrentUser, id: Uuid) -> AppResult<Value> {
    let w = row(state, id).await?;
    if !w.is_colo {
        return Ok(Value::Null);
    }
    let noc = user.caps.noc_manage;
    let devs: Vec<Value> = devices(state, id)
        .await?
        .into_iter()
        .map(|d| {
            let mut m = d.data.as_object().cloned().unwrap_or_default();
            m.insert("id".into(), json!(d.id));
            m.insert("no".into(), json!(d.no));
            m.insert("has_temp".into(), json!(d.bmc_temp_enc.is_some()));
            m.insert("has_pass".into(), json!(d.bmc_pass_enc.is_some()));
            Value::Object(m)
        })
        .collect();
    let team: Vec<Value> = team(state, id, &w).await?.into_iter().map(|t| json!({ "name": t[0], "code": t[1], "phone": t[2], "role": t[3] })).collect();
    let private: (String, bool) = private_ip(&w.colo);
    Ok(json!({
        "job_type": w.job_type, "info": w.colo, "devices": devs, "team": team, "checked": w.checked, "checklist": w.checklist,
        "customer_code": w.customer_code.replace('-', ""), "private_ip": private.0, "private_confirmed": private.1,
        "vr_user": if noc { text(&w.colo, "vr_user") } else { String::new() }, "has_vr_pass": noc && w.secrets.get("vr_pass").is_some(),
        "noc": noc, "job_types": JOB_TYPES.iter().map(|j| j.0).collect::<Vec<_>>(),
    }))
}

fn private_ip(colo: &Value) -> (String, bool) {
    (text(colo, "private_ip"), colo.get("private_confirmed").and_then(|v| v.as_bool()).unwrap_or(false))
}

/// Perangkat dan isian hanya berubah selama WO masih berjalan, oleh NOC atau teknisinya.
async fn editable(state: &AppState, user: &CurrentUser, id: Uuid) -> AppResult<(Row, String)> {
    let back = format!("/backend/wo/{id}");
    let w = row(state, id).await?;
    let assigned: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM work_order_assignees WHERE work_order_id = $1 AND user_id = $2)").bind(id).bind(user.id).fetch_one(&state.db).await?;
    if !(user.caps.noc_manage || assigned) {
        return Err(AppError::NotFound);
    }
    if !w.is_colo || !matches!(w.status.as_str(), "ASSIGNED" | "ON_THE_WAY" | "ON_SITE") {
        return Err(AppError::flash(back, "You cannot update this work order."));
    }
    Ok((w, back))
}

pub async fn save_info(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, Form(f): Form<HashMap<String, String>>) -> AppResult<Response> {
    let (w, back) = editable(&state, &user, id).await?;
    let mut colo = w.colo.as_object().cloned().unwrap_or_default();
    for k in WO_KEYS {
        if let Some(v) = f.get(k) {
            colo.insert(k.into(), json!(clip(v, 200)));
        }
    }
    let mut secrets = w.secrets.as_object().cloned().unwrap_or_default();
    // Login vRouter hanya diisi NOC.
    if user.caps.noc_manage {
        if let Some(v) = f.get("vr_user") {
            colo.insert("vr_user".into(), json!(clip(v, 80)));
        }
        if let Some(v) = f.get("vr_pass").filter(|v| !v.is_empty()) {
            secrets.insert("vr_pass".into(), json!(seal_secret(&state.cfg.app_secret, &clip(v, 200))));
        }
    }
    let job = f.get("job_type").filter(|j| JOB_TYPES.iter().any(|x| x.0 == j.as_str())).cloned().or(w.job_type);
    sqlx::query("UPDATE work_orders SET colo = $2, secrets = $3, job_type = $4 WHERE id = $1").bind(id).bind(Value::Object(colo)).bind(Value::Object(secrets)).bind(job).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "spk.colo_info", "work_order", Some(id), None).await?;
    Ok(redirect_ok(&back, "Saved."))
}

pub async fn add_device(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let (_, back) = editable(&state, &user, id).await?;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM wo_devices WHERE work_order_id = $1").bind(id).fetch_one(&state.db).await?;
    if count >= 42 {
        return Err(AppError::flash(back, "A work order holds at most 42 devices."));
    }
    insert_device(&state, id).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "spk.device_added", "work_order", Some(id), None).await?;
    Ok(redirect_ok(&back, "Device added."))
}

pub async fn insert_device(state: &AppState, wo: Uuid) -> AppResult<()> {
    sqlx::query(
        "WITH n AS (UPDATE work_orders SET device_seq = device_seq + 1 WHERE id = $1 RETURNING device_seq)
         INSERT INTO wo_devices (work_order_id, no, data) SELECT $1, device_seq, '{\"kind\":\"Server\"}'::jsonb FROM n",
    )
    .bind(wo)
    .execute(&state.db)
    .await?;
    Ok(())
}

pub async fn save_device(State(state): State<AppState>, Staff(user): Staff, Path((id, did)): Path<(Uuid, Uuid)>, Form(f): Form<HashMap<String, String>>) -> AppResult<Response> {
    let (_, back) = editable(&state, &user, id).await?;
    let old: Option<(Value,)> = sqlx::query_as("SELECT data FROM wo_devices WHERE id = $1 AND work_order_id = $2").bind(did).bind(id).fetch_optional(&state.db).await?;
    let Some((data,)) = old else { return Err(AppError::NotFound) };
    let mut data: Map<String, Value> = data.as_object().cloned().unwrap_or_default();
    for k in DEVICE_KEYS {
        if let Some(v) = f.get(k) {
            data.insert(k.into(), json!(clip(v, 120)));
        }
    }
    if let Some(v) = f.get("bmc_user") {
        data.insert("bmc_user".into(), json!(clip(v, 80)));
    }
    let seal = |k: &str| f.get(k).filter(|v| !v.is_empty()).map(|v| seal_secret(&state.cfg.app_secret, &clip(v, 200)));
    // Teknisi mengisi password sementara; NOC menyimpan password baru dan yang sementara dihapus.
    let temp = seal("bmc_temp");
    let new = if user.caps.noc_manage { seal("bmc_pass") } else { None };
    sqlx::query(
        "UPDATE wo_devices SET data = $2, bmc_pass_enc = COALESCE($4, bmc_pass_enc),
                bmc_temp_enc = CASE WHEN $4 IS NOT NULL THEN NULL ELSE COALESCE($3, bmc_temp_enc) END WHERE id = $1",
    )
    .bind(did)
    .bind(Value::Object(data))
    .bind(temp)
    .bind(new)
    .execute(&state.db)
    .await?;
    audit(&state.db, Some(user.id), Some(&user.email), "spk.device_saved", "work_order", Some(id), Some(json!({ "device": did }))).await?;
    Ok(redirect_ok(&back, "Saved."))
}

pub async fn delete_device(State(state): State<AppState>, Staff(user): Staff, Path((id, did)): Path<(Uuid, Uuid)>) -> AppResult<Response> {
    let (_, back) = editable(&state, &user, id).await?;
    sqlx::query("DELETE FROM wo_devices WHERE id = $1 AND work_order_id = $2").bind(did).bind(id).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "spk.device_removed", "work_order", Some(id), Some(json!({ "device": did }))).await?;
    Ok(redirect_ok(&back, "Device removed."))
}

pub async fn check(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>, axum_extra::extract::Form(f): axum_extra::extract::Form<CheckForm>) -> AppResult<Response> {
    let (w, back) = editable(&state, &user, id).await?;
    let checked: Vec<String> = w.checklist.iter().filter(|c| f.items.contains(c)).cloned().collect();
    sqlx::query("UPDATE work_orders SET checked = $2 WHERE id = $1").bind(id).bind(checked).execute(&state.db).await?;
    Ok(redirect_ok(&back, "Saved."))
}

#[derive(serde::Deserialize)]
pub struct CheckForm {
    #[serde(default)]
    items: Vec<String>,
}

/// Password dibuka satu per satu. Login vRouter: NOC. BMC sementara: NOC atau teknisinya. BMC baru: NOC.
pub async fn reveal(State(state): State<AppState>, Staff(user): Staff, Path((id, what)): Path<(Uuid, String)>) -> AppResult<Response> {
    let w = row(&state, id).await?;
    let assigned: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM work_order_assignees WHERE work_order_id = $1 AND user_id = $2)").bind(id).bind(user.id).fetch_one(&state.db).await?;
    let noc = user.caps.noc_manage;
    let sealed: Option<String> = if what == "vrouter" {
        noc.then(|| text(&w.secrets, "vr_pass")).filter(|s| !s.is_empty())
    } else {
        let did = Uuid::parse_str(&what).map_err(|_| AppError::NotFound)?;
        let d: Option<(Option<String>, Option<String>)> = sqlx::query_as("SELECT bmc_temp_enc, bmc_pass_enc FROM wo_devices WHERE id = $1 AND work_order_id = $2").bind(did).bind(id).fetch_optional(&state.db).await?;
        match d {
            Some((_, Some(p))) if noc => Some(p),
            Some((Some(t), None)) if noc || assigned => Some(t),
            _ => None,
        }
    };
    let plain = sealed.and_then(|s| open_secret(&state.cfg.app_secret, &s)).ok_or(AppError::NotFound)?;
    audit(&state.db, Some(user.id), Some(&user.email), "spk.password_shown", "work_order", Some(id), Some(json!({ "what": what }))).await?;
    Ok(no_store(Json(json!({ "password": plain }))))
}

fn no_store<T: IntoResponse>(r: T) -> Response {
    ([(axum::http::header::CACHE_CONTROL, "private, no-store")], r).into_response()
}

// ───────────── Sisi pelanggan ─────────────

/// WO Colocation terbaru dari SOF milik pelanggan yang sedang masuk.
async fn customer_wo(state: &AppState, user: &CurrentUser, doc: Uuid) -> AppResult<Option<(Uuid, Value, Value)>> {
    Ok(sqlx::query_as(
        "SELECT w.id, w.colo, w.secrets FROM work_orders w JOIN customers c ON c.id = w.customer_id
         WHERE w.ba_id = $1 AND c.user_id = $2 AND w.is_colo AND w.status <> 'CANCELLED' ORDER BY w.created_at DESC LIMIT 1",
    )
    .bind(doc)
    .bind(user.id)
    .fetch_optional(&state.db)
    .await?)
}

pub async fn customer_access(State(state): State<AppState>, user: CurrentUser, Path(doc): Path<Uuid>) -> AppResult<Response> {
    let out = match customer_wo(&state, &user, doc).await? {
        Some((_, colo, secrets)) if text(&colo, "access_type") == "VROUTER" => {
            let (ip, confirmed) = private_ip(&colo);
            json!({ "vrouter": true, "os": text(&colo, "vrouter_os"), "vr_ip": text(&colo, "vr_ip"), "vr_user": text(&colo, "vr_user"),
                    "has_password": secrets.get("vr_pass").is_some(), "private_ip": ip, "confirmed": confirmed })
        }
        _ => json!({ "vrouter": false }),
    };
    Ok(no_store(Json(out)))
}

pub async fn customer_password(State(state): State<AppState>, user: CurrentUser, Path(doc): Path<Uuid>) -> AppResult<Response> {
    let Some((wo, _, secrets)) = customer_wo(&state, &user, doc).await? else { return Err(AppError::NotFound) };
    let plain = open_secret(&state.cfg.app_secret, &text(&secrets, "vr_pass")).ok_or(AppError::NotFound)?;
    audit(&state.db, Some(user.id), Some(&user.email), "spk.password_shown", "work_order", Some(wo), Some(json!({ "what": "vrouter" }))).await?;
    Ok(no_store(Json(json!({ "password": plain }))))
}

pub async fn customer_private_ip(State(state): State<AppState>, user: CurrentUser, Path(doc): Path<Uuid>, Form(f): Form<HashMap<String, String>>) -> AppResult<Response> {
    let back = format!("/user/docs/{doc}");
    let Some((wo, colo, _)) = customer_wo(&state, &user, doc).await? else { return Err(AppError::NotFound) };
    let ip = clip(f.get("private_ip").map(String::as_str).unwrap_or_default(), 120);
    if ip.is_empty() || !ip.chars().all(|c| c.is_ascii_hexdigit() || ".:/".contains(c)) {
        return Err(AppError::flash(back, "Enter an IP address, for example 192.168.10.1/24."));
    }
    if private_ip(&colo).1 {
        return Err(AppError::flash(back, "The technician already confirmed this address. Open a ticket to change it."));
    }
    sqlx::query("UPDATE work_orders SET colo = jsonb_set(colo, '{private_ip}', to_jsonb($2::text)) WHERE id = $1").bind(wo).bind(&ip).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "spk.private_ip", "work_order", Some(wo), Some(json!({ "ip": ip }))).await?;
    Ok(redirect_ok(&back, "Saved."))
}

pub async fn confirm_private(State(state): State<AppState>, Staff(user): Staff, Path(id): Path<Uuid>) -> AppResult<Response> {
    let (w, back) = editable(&state, &user, id).await?;
    if private_ip(&w.colo).0.is_empty() {
        return Err(AppError::flash(back, "The customer has not filled in the private IP yet."));
    }
    sqlx::query("UPDATE work_orders SET colo = jsonb_set(colo, '{private_confirmed}', 'true') WHERE id = $1").bind(id).execute(&state.db).await?;
    audit(&state.db, Some(user.id), Some(&user.email), "spk.private_ip_confirmed", "work_order", Some(id), None).await?;
    Ok(redirect_ok(&back, "Saved."))
}

/// Alasan WO belum boleh ditutup.
pub async fn blocker(state: &AppState, id: Uuid) -> AppResult<Option<&'static str>> {
    let w = row(state, id).await?;
    if !w.is_colo {
        return Ok(None);
    }
    if w.checklist.iter().any(|c| !w.checked.contains(c)) {
        return Ok(Some("Tick every item on the checklist first."));
    }
    let devs = devices(state, id).await?;
    if devs.is_empty() || devs.iter().any(|d| ["name", "brand", "serial", "u_pos"].iter().any(|k| text(&d.data, k).is_empty())) {
        return Ok(Some("Fill in the name, brand, serial number and U position of every device first."));
    }
    Ok(None)
}

/// Ringkasan SN dan IP seluruh perangkat, dibawa ke SAC.
pub async fn summary_sn_ip(state: &AppState, id: Uuid) -> AppResult<Option<(String, String)>> {
    let devs = devices(state, id).await?;
    if devs.is_empty() {
        return Ok(None);
    }
    let join = |k: &str| clip(&devs.iter().filter(|d| !text(&d.data, k).is_empty()).map(|d| format!("{} {}", text(&d.data, "name"), text(&d.data, k))).collect::<Vec<_>>().join(", "), 200);
    Ok(Some((join("serial"), join("ip"))))
}

/// Data rak dan perangkat dari WO Colocation untuk isian awal SAC.
pub async fn sac_fields(state: &AppState, ba_id: Uuid) -> AppResult<Vec<(&'static str, String)>> {
    let wo: Option<(Uuid, Value)> = sqlx::query_as("SELECT id, colo FROM work_orders WHERE ba_id = $1 AND is_colo AND status = 'DONE' ORDER BY completed_at DESC LIMIT 1").bind(ba_id).fetch_optional(&state.db).await?;
    let Some((id, colo)) = wo else { return Ok(Vec::new()) };
    let devs = devices(state, id).await?;
    let lines: Vec<String> = devs
        .iter()
        .map(|d| {
            let name = [format!("{} - {}", d.no, or_dash(text(&d.data, "name"))), kind_of(&d.data), text(&d.data, "brand")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
            format!("{} | {} | {}", name.replace('|', "/"), text(&d.data, "u_pos"), text(&d.data, "serial").replace('|', "/"))
        })
        .collect();
    let mut us: Vec<String> = devs.iter().map(|d| text(&d.data, "u_pos")).filter(|u| !u.is_empty()).collect();
    us.dedup();
    Ok(vec![
        ("rack_dc", text(&colo, "location")),
        ("rack_room", text(&colo, "room_row")),
        ("rack_no", text(&colo, "rack")),
        ("rack_side", text(&colo, "rack_side")),
        ("rack_u", us.join(", ")),
        ("rack_devices", clip(&lines.join("\n"), 2000)),
        ("bandwidth", text(&colo, "bandwidth")),
    ])
}

// ───────────── PDF ─────────────

fn t(s: &str, en: &str) -> String {
    bi(s, en)
}

fn or_dash(v: String) -> String {
    if v.is_empty() { "-".into() } else { v }
}

fn table(cols: &[(&str, f32)], rows: Vec<Vec<String>>) -> SofBlock {
    let en = |c: &str| match c {
        "Nama" => "Name",
        "Jenis, merek, model" => "Type, brand, model",
        "Jenis" => "Type",
        "Merek / model" => "Brand / model",
        "Daya (A)" => "Power (A)",
        "Jaringan" => "Network",
        "BMC (internal)" => "BMC (internal)",
        other => return other.to_string(),
    }
    .to_string();
    SofBlock::Table(FormTable { title: Some(String::new()), cols: cols.iter().map(|(c, w)| (bi(c, &en(c)), *w, false)).collect(), rows })
}

fn bar(n: &mut usize, title: &str) -> SofBlock {
    *n += 1;
    SofBlock::Bar(format!("{n}. {title}"), None)
}

fn kind_of(d: &Value) -> String {
    let k = text(d, "kind");
    if k == "Lainnya" { or_dash(text(d, "kind_other")) } else { k }
}

pub struct PdfContext {
    pub customer: String,
    pub pic: String,
    pub quote_no: String,
    pub sof_no: String,
    pub service: String,
    pub schedule: String,
    pub instructions: String,
    pub report: String,
    pub started: String,
    pub finished: String,
}

/// Menyusun isi PDF WO Colocation ke `doc`: Terbit (ringkas) atau Selesai (lengkap + datek + foto).
pub async fn fill_pdf(state: &AppState, id: Uuid, done: bool, c: PdfContext, photos: Vec<(String, SigImage)>, doc: &mut FormDoc) -> AppResult<()> {
    let w = row(state, id).await?;
    let devs = devices(state, id).await?;
    let team = team(state, id, &w).await?;
    let info = |k: &str| text(&w.colo, k);
    let code = w.customer_code.replace('-', "");
    let job = w.job_type.clone().unwrap_or_default();
    let vrouter = info("access_type") == "VROUTER";
    let location = [info("location"), info("room_row")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
    let rack = [info("rack"), info("rack_side"), info("pdu")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
    let access = if vrouter { "Akses vRouter".to_string() } else { "Akses P2P".to_string() };
    // Tiap teknisi satu kolom yang dibaca ke bawah; dua orang berdampingan.
    let person = |m: Option<&[String; 4]>| -> Vec<(String, String)> {
        m.map(|m| vec![(m[3].clone(), or_dash(m[0].clone())), (t("ID karyawan", "Employee ID"), or_dash(m[1].clone())), (t("No. HP", "Phone"), or_dash(m[2].clone()))])
            .unwrap_or_default()
    };
    let team_blocks: Vec<SofBlock> = team.chunks(2).map(|pair| SofBlock::Cols(person(pair.first()), person(pair.get(1)))).collect();
    let port_cols: [(&str, f32); 5] = [("No", 10.0), ("Port", 30.0), ("VLAN", 22.0), ("IP", 50.0), ("Gateway", 0.0)];
    let net_rows: Vec<Vec<String>> = devs.iter().map(|d| vec![d.no.to_string(), or_dash(text(&d.data, "port")), or_dash(text(&d.data, "vlan")), or_dash(text(&d.data, "ip")), or_dash(text(&d.data, "gateway"))]).collect();
    let bmc: Vec<&Device> = devs.iter().filter(|d| !text(&d.data, "bmc_port").is_empty() || !text(&d.data, "bmc_ip").is_empty()).collect();
    let bmc_title = [info("sw_bmc"), Some(info("bmc_vlan")).filter(|v| !v.is_empty()).map(|v| format!("VLAN {v}")).unwrap_or_default(), Some(info("bmc_gateway")).filter(|v| !v.is_empty()).map(|v| format!("gateway {v}")).unwrap_or_default()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let access_title = if info("sw_access").is_empty() { access.clone() } else { format!("{access} ({})", info("sw_access")) };
    let with = |base: &str, extra: &str| if extra.is_empty() { base.to_string() } else { format!("{base} ({extra})") };
    let vr_rows = |rows: &mut Vec<(String, String)>| {
        if vrouter {
            rows.push((t("vRouter", "vRouter"), [info("vrouter_os"), info("vr_ip")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")));
            if info("vrouter_os") == "CHR" {
                rows.push((t("Lisensi", "License"), info("vr_license")));
            }
            let (ip, ok) = private_ip(&w.colo);
            let ip = if ip.is_empty() { ip } else { format!("{ip}{}", if ok { " (dikonfirmasi)" } else { "" }) };
            rows.push((t("Akses Privat", "Private access"), ip));
        }
    };
    let mut n = 0;
    let mut b: Vec<SofBlock> = Vec::new();
    let filled = |rows: Vec<(String, String)>| rows.into_iter().map(|(k, v)| (k, or_dash(v))).collect::<Vec<_>>();
    let status = if done { t("Selesai", "Completed") } else { t("Terbit", "Issued") };
    let summary_head = vec![(t("ID Pelanggan", "Customer ID"), w.customer_code.clone()), (t("Jenis Pekerjaan", "Type of work"), or_dash(job)), (t("Jadwal", "Schedule"), c.schedule.clone()), ("Status".to_string(), status)];
    if !done {
        doc.summary = Some((summary_head, (String::new(), String::new())));
        b.push(bar(&mut n, &t("Lokasi", "Location")));
        let rows = vec![(t("Pelanggan", "Customer"), c.customer.clone()), (t("Lokasi", "Location"), location), (t("PIC Lokasi", "Site contact"), c.pic.clone()), (t("Rack / PDU", "Rack / PDU"), rack)];
        b.push(SofBlock::Kv(filled(rows)));
        b.push(bar(&mut n, &t("Teknisi", "Technicians")));
        b.extend(team_blocks);
        b.push(bar(&mut n, &t("Perangkat", "Devices")));
        b.push(table(
            &[("No", 10.0), ("Nama", 28.0), ("Jenis, merek, model", 0.0), ("SN", 34.0), ("U", 14.0)],
            devs.iter().map(|d| vec![d.no.to_string(), or_dash(text(&d.data, "name")), [kind_of(&d.data), text(&d.data, "brand")].into_iter().filter(|s| !s.is_empty() && s != "-").collect::<Vec<_>>().join(", "), or_dash(text(&d.data, "serial")), or_dash(text(&d.data, "u_pos"))]).collect(),
        ));
        b.push(bar(&mut n, &access_title));
        b.push(table(&port_cols, net_rows));
        let mut rows = Vec::new();
        vr_rows(&mut rows);
        if !rows.is_empty() {
            b.push(SofBlock::Kv(filled(rows)));
        }
        if !bmc.is_empty() {
            b.push(bar(&mut n, &with("BMC", &bmc_title)));
            b.push(table(&[("No", 10.0), ("Port", 30.0), ("IP", 0.0)], bmc.iter().map(|d| vec![d.no.to_string(), or_dash(text(&d.data, "bmc_port")), or_dash(text(&d.data, "bmc_ip"))]).collect()));
        }
        let label = format!("{code} - No - Nama");
        let mut note = vec![format!("Pasang {} perangkat di rack {}, tempel label {label}. Checklist, hasil dan foto diisi di aplikasi.", devs.len(), or_dash(info("rack")))];
        if !c.instructions.is_empty() {
            note.push(c.instructions.clone());
        }
        b.push(SofBlock::Note(format!("{}: {}", t("Instruksi", "Instructions"), note.join(" ")), true));
        b.push(SofBlock::Signatures);
    } else {
        doc.summary = Some((summary_head, (String::new(), String::new())));
        b.push(bar(&mut n, &t("Data pelanggan", "Customer data")));
        b.push(SofBlock::Kv(filled(vec![(t("Pelanggan", "Customer"), c.customer.clone()), (t("PIC Lokasi", "Site contact"), c.pic.clone()), (t("Penawaran", "Quotation"), c.quote_no.clone()), (t("Formulir Berlangganan", "Subscription form"), c.sof_no.clone())])));
        b.push(bar(&mut n, &t("Teknisi", "Technicians")));
        b.extend(team_blocks);
        b.push(bar(&mut n, &t("Rincian layanan", "Service details")));
        let mut rows = vec![
            (t("Layanan", "Service"), c.service.clone()), (t("No. rack", "Rack"), info("rack")), (t("Lokasi", "Location"), info("location")), (t("Sisi rack", "Rack side"), info("rack_side")),
            (t("Ruang / baris", "Room / row"), info("room_row")), (t("PDU / outlet", "PDU / outlet"), info("pdu")), (t("Daya", "Power"), info("power")), (t("Akses", "Access"), access.clone()),
            (t("IPv6", "IPv6"), info("ipv6")), (t("Bandwidth", "Bandwidth"), info("bandwidth")), (t("DNS", "DNS"), info("dns")), (t("Pemakaian daya", "Power usage"), info("usage")),
        ];
        if vrouter {
            rows.retain(|r| r.0 != t("Akses", "Access"));
        }
        vr_rows(&mut rows);
        b.push(SofBlock::Kv(filled(rows)));
        b.push(bar(&mut n, &t("Perangkat pelanggan", "Customer devices")));
        b.push(table(
            &[("No", 10.0), ("Jenis", 22.0), ("Nama", 24.0), ("Merek / model", 0.0), ("SN", 34.0), ("U", 12.0), ("Daya (A)", 18.0)],
            devs.iter().map(|d| vec![d.no.to_string(), kind_of(&d.data), or_dash(text(&d.data, "name")), or_dash(text(&d.data, "brand")), or_dash(text(&d.data, "serial")), or_dash(text(&d.data, "u_pos")), or_dash(text(&d.data, "power"))]).collect(),
        ));
        b.push(bar(&mut n, &t("Checklist dan hasil", "Checklist and results")));
        b.push(SofBlock::Checks(w.checklist.iter().map(|i| (i.clone(), w.checked.contains(i))).collect()));
        b.push(SofBlock::Kv(filled(vec![(t("Jam mulai", "Start"), c.started.clone()), (t("Jam selesai", "Finish"), c.finished.clone())])));
        b.push(SofBlock::Wide(vec![(t("Laporan", "Report"), or_dash(c.report.clone()))]));
        b.push(SofBlock::Signatures);
        b.push(SofBlock::PageBreak);
        for d in &devs {
            let has_bmc = bmc.iter().any(|x| x.id == d.id);
            let cell = |k: &str| or_dash(text(&d.data, k));
            let other = |v: String| if has_bmc { or_dash(v) } else { "-".into() };
            let title = [format!("{} - {}", d.no, or_dash(text(&d.data, "name"))), kind_of(&d.data), text(&d.data, "brand")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
            b.push(SofBlock::Bar(title, None));
            b.push(table(
                &[("Jaringan", 40.0), (access.as_str(), 70.0), ("BMC (internal)", 0.0)],
                vec![
                    vec!["Switch / port".into(), [info("sw_access"), text(&d.data, "port")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "), other([info("sw_bmc"), text(&d.data, "bmc_port")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "))],
                    vec!["VLAN ID".into(), cell("vlan"), other(info("bmc_vlan"))],
                    vec!["IP".into(), cell("ip"), other(text(&d.data, "bmc_ip"))],
                    vec!["Gateway".into(), cell("gateway"), other(info("bmc_gateway"))],
                    vec!["Username".into(), "-".into(), other(text(&d.data, "bmc_user"))],
                    vec!["Password".into(), "-".into(), other(if d.bmc_temp_enc.is_some() || d.bmc_pass_enc.is_some() { "Tidak dicetak".into() } else { String::new() })],
                ],
            ));
        }
        if !photos.is_empty() {
            b.push(SofBlock::PageBreak);
            b.push(SofBlock::Bar(t("Foto pekerjaan", "Work photos"), None));
            b.push(SofBlock::Photos(photos));
        }
    }
    doc.blocks = b;
    Ok(())
}

