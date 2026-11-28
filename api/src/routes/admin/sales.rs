//! Sales / promotions (FINANCE.md #23–27): CRUD, loss check, smart picks, go-live/end, report.
//! Effective storefront price comes from `money::effective` via `catalog::Pricing` (snapshot ⋈ live sales).

use std::collections::HashMap;

use axum::{
    extract::{Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{de::IgnoredAny, Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::catalog::slugify;
use crate::{
    audit::{self, AuditCtx},
    auth::AdminUser,
    error::{AppError, AppResult},
    money::{self, Fx},
    settings,
    state::AppState,
};

const EDIT: &[&str] = &["editor"];
pub const CONFIRM_PHRASE: &str = "CONFIRM LOSS";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/sales", get(list).post(create))
        .route("/sales/preview", post(preview))
        .route("/sales/smart-picks", get(smart_picks))
        .route("/sales/{id}", get(get_one).put(update))
        .route("/sales/{id}/go-live", post(go_live))
        .route("/sales/{id}/end", post(end))
        .route("/sales/{id}/report", get(report))
        .route("/variants", get(variants_search))
}

/// `GET /api/sales/active` — storefront SALE tab + banner.
pub fn public_router() -> Router<AppState> {
    Router::new().route("/sales/active", get(active))
}

// ── shapes ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: Option<Uuid>,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SaleIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "status")]
    _status: Option<IgnoredAny>,
    name: String,
    #[serde(rename = "type")]
    kind: String,
    value: i64,
    #[serde(default)]
    targets: Vec<Target>,
    #[serde(default)]
    exclude_variant_ids: Vec<Uuid>,
    #[serde(default = "yes")]
    block_codes: bool,
    starts_at: Option<DateTime<Utc>>,
    ends_at: Option<DateTime<Utc>>,
    banner_text: Option<String>,
    #[serde(default)]
    template: bool,
}

fn yes() -> bool {
    true
}

fn validate(s: &SaleIn) -> AppResult<()> {
    if s.name.trim().is_empty() {
        return Err(AppError::bad("invalid_sale", "Name is required"));
    }
    match s.kind.as_str() {
        "percent" if (1..=90).contains(&s.value) => {}
        "fixed" | "set_price" if s.value > 0 => {}
        _ => return Err(AppError::bad("invalid_value", "Percent 1–90, or a positive AUD amount")),
    }
    if s.targets.is_empty() {
        return Err(AppError::bad("invalid_targets", "Pick what the sale applies to"));
    }
    for t in &s.targets {
        let ok = match t.kind.as_str() {
            "all" => true,
            "collection" | "product" | "variant" => t.id.is_some(),
            _ => false,
        };
        if !ok {
            return Err(AppError::bad("invalid_targets", "Each target needs a type and id"));
        }
    }
    if let (Some(a), Some(b)) = (s.starts_at, s.ends_at) {
        if b <= a {
            return Err(AppError::bad("invalid_dates", "End must be after start"));
        }
    }
    Ok(())
}

// ── target resolution ──────────────────────────────────────────

/// Active variants matched by targets (excluded ids are NOT removed here).
pub async fn resolve(conn: &mut PgConnection, targets: &[Target]) -> AppResult<Vec<Uuid>> {
    let all = targets.iter().any(|t| t.kind == "all");
    let ids = |k: &str| targets.iter().filter(|t| t.kind == k).filter_map(|t| t.id).collect::<Vec<_>>();
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT v.id FROM variants v JOIN products p ON p.id = v.product_id
         WHERE p.status = 'active' AND (
            $1 OR v.id = ANY($2) OR v.product_id = ANY($3)
            OR v.product_id IN (SELECT product_id FROM collection_products WHERE collection_id = ANY($4)))
         ORDER BY p.sort, p.title, v.position",
    )
    .bind(all)
    .bind(ids("variant"))
    .bind(ids("product"))
    .bind(ids("collection"))
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

async fn label_targets(conn: &mut PgConnection, targets: &mut [Target]) -> AppResult<()> {
    for t in targets.iter_mut() {
        t.label = match (t.kind.as_str(), t.id) {
            ("all", _) => "Everything".into(),
            ("collection", Some(id)) => sqlx::query_as::<_, (String,)>("SELECT title FROM collections WHERE id = $1")
                .bind(id).fetch_optional(&mut *conn).await?.map(|r| r.0).unwrap_or_default(),
            ("product", Some(id)) => sqlx::query_as::<_, (String,)>("SELECT title FROM products WHERE id = $1")
                .bind(id).fetch_optional(&mut *conn).await?.map(|r| r.0).unwrap_or_default(),
            ("variant", Some(id)) => sqlx::query_as::<_, (String,)>(
                "SELECT p.title || ' — ' || v.sku FROM variants v JOIN products p ON p.id = v.product_id WHERE v.id = $1")
                .bind(id).fetch_optional(&mut *conn).await?.map(|r| r.0).unwrap_or_default(),
            _ => String::new(),
        };
    }
    Ok(())
}

fn variant_label(options: &Value) -> String {
    options.as_object().map(|o| o.values().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" / ")).unwrap_or_default()
}

// ── loss check ─────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct LossRow {
    pub variant_id: Uuid,
    pub product_id: Uuid,
    pub product_title: String,
    pub variant_label: String,
    pub sku: String,
    pub price_aud: i64,
    pub sale_price_aud: i64,
    pub landed_cost_aud: i64,
    pub fee_aud: i64,
    pub ship_aud: i64,
    pub margin_aud: i64,
    pub margin_pct: f64,
    pub flag: &'static str,
    pub worst_case_margin_aud: i64,
    pub stock: i32,
    pub excluded: bool,
}

pub struct Check {
    pub rows: Vec<LossRow>,
    pub summary: Value,
}

/// FINANCE.md #24: `margin = round(sale/1.1) − landed − (sale × fee_pct + fee_fixed) − est_shipping`.
fn margin(sale: i64, landed: i64, fin: &settings::Finance) -> (i64, i64, f64) {
    let ex = (sale as f64 / 1.1).round() as i64;
    let fee = (sale as f64 * fin.stripe_fee_pct / 100.0).round() as i64 + fin.stripe_fee_fixed_aud;
    let m = ex - landed - fee - fin.est_shipping_cost_aud;
    let pct = if ex > 0 { (m as f64 / ex as f64 * 1000.0).round() / 10.0 } else { 0.0 };
    (m, fee, pct)
}

pub async fn loss_check(
    db: &PgPool,
    kind: &str,
    value: i64,
    targets: &[Target],
    excluded: &[Uuid],
    block_codes: bool,
) -> AppResult<Check> {
    let fin = settings::finance(db).await?;
    let fx = Fx::load(db).await?;
    let mut conn = db.acquire().await?;
    let ids = resolve(&mut conn, targets).await?;
    let rows: Vec<(Uuid, Uuid, String, String, Value, i64, i32, i64)> = sqlx::query_as(
        "SELECT v.id, p.id, p.title, v.sku, v.options, v.price, v.stock,
                COALESCE(c.manual_cost_aud, c.avg_cost_aud, 0)
         FROM variants v JOIN products p ON p.id = v.product_id LEFT JOIN variant_costs c ON c.variant_id = v.id
         WHERE v.id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    // Largest still-usable code (worst case), unless the sale blocks codes.
    let codes: Vec<(String, String, i64, String, Vec<Uuid>)> = if block_codes {
        vec![]
    } else {
        sqlx::query_as(
            "SELECT code, kind, value, scope, scope_ids FROM discount_codes
             WHERE active AND NOT exclude_sale AND kind IN ('percent','fixed')
               AND (starts_at IS NULL OR starts_at <= now()) AND (ends_at IS NULL OR ends_at > now())
               AND (usage_limit IS NULL OR times_used < usage_limit)",
        )
        .fetch_all(&mut *conn)
        .await?
    };
    let coll: HashMap<Uuid, Vec<Uuid>> = {
        let r: Vec<(Uuid, Uuid)> = sqlx::query_as("SELECT product_id, collection_id FROM collection_products")
            .fetch_all(&mut *conn)
            .await?;
        let mut m: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
        for (p, c) in r {
            m.entry(p).or_default().push(c);
        }
        m
    };
    let by_id: HashMap<Uuid, _> = rows.into_iter().map(|r| (r.0, r)).collect();
    let mut out = vec![];
    let (mut before, mut after) = (0i64, 0i64);
    let mut worst_code: Option<(String, i64)> = None;
    for vid in &ids {
        let Some((v_id, pid, title, sku, opts, price, stock, cost)) = by_id.get(vid).cloned() else { continue };
        let sale = money::sale_amount(&fx, price, kind, value, money::BASE);
        let (m, fee, pct) = margin(sale, cost, &fin);
        let (m_before, _, _) = margin(price, cost, &fin);
        // Worst case: biggest applicable code on top of the sale price.
        let mut worst = sale;
        for (code, ck, cv, scope, sids) in &codes {
            let applies = match scope.as_str() {
                "products" => sids.contains(&pid),
                "collections" => coll.get(&pid).is_some_and(|cs| cs.iter().any(|c| sids.contains(c))),
                _ => true,
            };
            if !applies {
                continue;
            }
            let p = if ck == "percent" { sale * (100 - cv.clamp(&0, &100)) / 100 } else { (sale - cv).max(0) };
            if p < worst {
                worst = p;
                if worst_code.as_ref().is_none_or(|(_, w)| sale - p > *w) {
                    worst_code = Some((code.clone(), sale - p));
                }
            }
        }
        let (wm, _, _) = margin(worst, cost, &fin);
        let flag = if m < 0 { "loss" } else if pct < fin.target_margin_pct { "thin" } else { "ok" };
        let is_excluded = excluded.contains(&v_id);
        if !is_excluded {
            before += m_before * stock.max(0) as i64;
            after += m * stock.max(0) as i64;
        }
        out.push(LossRow {
            variant_id: v_id,
            product_id: pid,
            product_title: title,
            variant_label: variant_label(&opts),
            sku,
            price_aud: price,
            sale_price_aud: sale,
            landed_cost_aud: cost,
            fee_aud: fee,
            ship_aud: fin.est_shipping_cost_aud,
            margin_aud: m,
            margin_pct: pct,
            flag,
            worst_case_margin_aud: wm,
            stock,
            excluded: is_excluded,
        });
    }
    let live: Vec<&LossRow> = out.iter().filter(|r| !r.excluded).collect();
    let products = live.iter().map(|r| r.product_id).collect::<std::collections::HashSet<_>>().len();
    let summary = json!({
        "products": products,
        "variants": live.len(),
        "loss": live.iter().filter(|r| r.flag == "loss").count(),
        "thin": live.iter().filter(|r| r.flag == "thin").count(),
        "est_margin_before_aud": before,
        "est_margin_after_aud": after,
        "margin_impact_aud": after - before,
        "worst_case_code": worst_code.map(|w| w.0),
    });
    Ok(Check { rows: out, summary })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewIn {
    #[serde(rename = "type")]
    kind: String,
    value: i64,
    targets: Vec<Target>,
    #[serde(default)]
    exclude_variant_ids: Vec<Uuid>,
    #[serde(default = "yes")]
    block_codes: bool,
}

async fn preview(State(st): State<AppState>, a: AdminUser, Json(b): Json<PreviewIn>) -> AppResult<Json<Value>> {
    a.require(EDIT)?;
    let c = loss_check(&st.db, &b.kind, b.value, &b.targets, &b.exclude_variant_ids, b.block_codes).await?;
    Ok(Json(json!({ "variants": c.rows, "summary": c.summary })))
}

// ── CRUD ───────────────────────────────────────────────────────

async fn load(conn: &mut PgConnection, id: Uuid) -> AppResult<Value> {
    let (mut v,): (Value,) = sqlx::query_as(
        "SELECT jsonb_build_object('id', id, 'name', name, 'status', status, 'type', type, 'value', value,
                'block_codes', block_codes, 'starts_at', starts_at, 'ends_at', ends_at, 'banner_text', banner_text, 'template', template)
         FROM sales WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(AppError::NotFound)?;
    let targets: Vec<(String, Option<Uuid>)> =
        sqlx::query_as("SELECT target_type, target_id FROM sale_targets WHERE sale_id = $1 ORDER BY position")
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
    let mut targets: Vec<Target> = targets.into_iter().map(|(kind, id)| Target { kind, id, label: String::new() }).collect();
    label_targets(conn, &mut targets).await?;
    let ex: Vec<(Uuid,)> = sqlx::query_as("SELECT variant_id FROM sale_excludes WHERE sale_id = $1").bind(id).fetch_all(&mut *conn).await?;
    v["targets"] = json!(targets);
    v["exclude_variant_ids"] = json!(ex.into_iter().map(|r| r.0).collect::<Vec<_>>());
    Ok(v)
}

#[derive(Deserialize)]
struct ListQ {
    status: Option<String>,
}

async fn list(State(st): State<AppState>, a: AdminUser, Query(q): Query<ListQ>) -> AppResult<Json<Value>> {
    a.require(EDIT)?;
    let ids: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT s.id, (SELECT count(*) FROM sale_variant_snapshot x WHERE x.sale_id = s.id)
         FROM sales s WHERE ($1::text IS NULL OR s.status = $1)
         ORDER BY (s.status = 'live') DESC, (s.status = 'scheduled') DESC, s.created_at DESC LIMIT 100",
    )
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .fetch_all(&st.db)
    .await?;
    let mut conn = st.db.acquire().await?;
    let mut items = vec![];
    for (id, snap_count) in &ids {
        let mut s = load(&mut conn, *id).await?;
        let targets: Vec<Target> = serde_json::from_value(s["targets"].clone()).unwrap_or_default();
        let count = if *snap_count > 0 {
            *snap_count as usize
        } else {
            let ex: Vec<Uuid> = serde_json::from_value(s["exclude_variant_ids"].clone()).unwrap_or_default();
            resolve(&mut conn, &targets).await?.into_iter().filter(|v| !ex.contains(v)).count()
        };
        s["targets_summary"] = json!(targets.iter().map(|t| t.label.clone()).collect::<Vec<_>>().join(", "));
        s["variants"] = json!(count);
        if let Some(o) = s.as_object_mut() {
            o.remove("targets");
            o.remove("exclude_variant_ids");
            o.remove("template");
        }
        items.push(s);
    }
    Ok(Json(json!({ "total": items.len(), "items": items })))
}

async fn get_one(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(EDIT)?;
    let mut c = st.db.acquire().await?;
    Ok(Json(load(&mut c, id).await?))
}

async fn write(conn: &mut PgConnection, id: Uuid, s: &SaleIn) -> AppResult<()> {
    sqlx::query("DELETE FROM sale_targets WHERE sale_id = $1").bind(id).execute(&mut *conn).await?;
    for (i, t) in s.targets.iter().enumerate() {
        sqlx::query("INSERT INTO sale_targets (sale_id, target_type, target_id, position) VALUES ($1,$2,$3,$4)")
            .bind(id)
            .bind(&t.kind)
            .bind(if t.kind == "all" { None } else { t.id })
            .bind(i as i32)
            .execute(&mut *conn)
            .await?;
    }
    sqlx::query("DELETE FROM sale_excludes WHERE sale_id = $1").bind(id).execute(&mut *conn).await?;
    for v in &s.exclude_variant_ids {
        sqlx::query("INSERT INTO sale_excludes (sale_id, variant_id) VALUES ($1,$2) ON CONFLICT DO NOTHING")
            .bind(id)
            .bind(v)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn create(State(st): State<AppState>, a: AdminUser, Json(s): Json<SaleIn>) -> AppResult<Json<Value>> {
    a.require(EDIT)?;
    validate(&s)?;
    let mut tx = st.db.begin().await?;
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO sales (name, type, value, starts_at, ends_at, block_codes, banner_text, template)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
    )
    .bind(s.name.trim())
    .bind(&s.kind)
    .bind(s.value)
    .bind(s.starts_at)
    .bind(s.ends_at)
    .bind(s.block_codes)
    .bind(s.banner_text.as_deref().map(str::trim).filter(|b| !b.is_empty()))
    .bind(s.template)
    .fetch_one(&mut *tx)
    .await?;
    write(&mut tx, id, &s).await?;
    let after = load(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "sale.create", "sale", Some(id.to_string()), None, Some(after)).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id })))
}

async fn update(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(s): Json<SaleIn>) -> AppResult<Json<Value>> {
    a.require(EDIT)?;
    validate(&s)?;
    let mut tx = st.db.begin().await?;
    let before = load(&mut tx, id).await?;
    if before["status"] != "draft" && before["status"] != "scheduled" {
        return Err(AppError::Conflict("not_editable", "Live or ended sales can't be edited".into()));
    }
    // Editing a scheduled sale drops it back to draft: it must be re-confirmed (loss check).
    sqlx::query(
        "UPDATE sales SET name=$2, type=$3, value=$4, starts_at=$5, ends_at=$6, block_codes=$7, banner_text=$8, template=$9,
           status = 'draft', updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(s.name.trim())
    .bind(&s.kind)
    .bind(s.value)
    .bind(s.starts_at)
    .bind(s.ends_at)
    .bind(s.block_codes)
    .bind(s.banner_text.as_deref().map(str::trim).filter(|b| !b.is_empty()))
    .bind(s.template)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM sale_variant_snapshot WHERE sale_id = $1").bind(id).execute(&mut *tx).await?;
    write(&mut tx, id, &s).await?;
    let after = load(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "sale.update", "sale", Some(id.to_string()), Some(before), Some(after)).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id })))
}

// ── lifecycle ──────────────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct GoLive {
    confirm_loss: Option<String>,
}

async fn go_live(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, body: Option<Json<GoLive>>) -> AppResult<Json<Value>> {
    a.require(EDIT)?;
    let b = body.map(|b| b.0).unwrap_or_default();
    let mut conn = st.db.acquire().await?;
    let s = load(&mut conn, id).await?;
    drop(conn);
    if s["status"] != "draft" && s["status"] != "scheduled" {
        return Err(AppError::Conflict("not_editable", "This sale is already live or ended".into()));
    }
    let targets: Vec<Target> = serde_json::from_value(s["targets"].clone()).unwrap_or_default();
    let excluded: Vec<Uuid> = serde_json::from_value(s["exclude_variant_ids"].clone()).unwrap_or_default();
    let check = loss_check(&st.db, s["type"].as_str().unwrap_or_default(), s["value"].as_i64().unwrap_or(0), &targets, &excluded,
        s["block_codes"].as_bool().unwrap_or(true)).await?;
    let rows: Vec<&LossRow> = check.rows.iter().filter(|r| !r.excluded).collect();
    if rows.is_empty() {
        return Err(AppError::unprocessable("no_variants", "This sale doesn't match any active products"));
    }
    let losses = rows.iter().filter(|r| r.flag == "loss").count();
    if losses > 0 && b.confirm_loss.as_deref() != Some(CONFIRM_PHRASE) {
        return Err(AppError::unprocessable("loss_unconfirmed", format!("{losses} variants sell at a loss — type {CONFIRM_PHRASE} to continue")));
    }
    let now = Utc::now();
    let starts = s["starts_at"].as_str().and_then(|d| d.parse::<DateTime<Utc>>().ok());
    let ends = s["ends_at"].as_str().and_then(|d| d.parse::<DateTime<Utc>>().ok());
    if ends.is_some_and(|e| e <= now) {
        return Err(AppError::bad("invalid_dates", "The end date has passed"));
    }
    let status = if starts.is_some_and(|t| t > now) { "scheduled" } else { "live" };
    let mut tx = st.db.begin().await?;
    sqlx::query("DELETE FROM sale_variant_snapshot WHERE sale_id = $1").bind(id).execute(&mut *tx).await?;
    for r in &rows {
        sqlx::query(
            "INSERT INTO sale_variant_snapshot (sale_id, variant_id, price_before, sale_price, cost_at_live, flag) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(r.variant_id)
        .bind(r.price_aud)
        .bind(r.sale_price_aud)
        .bind(r.landed_cost_aud)
        .bind(r.flag)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE sales SET status = $2, starts_at = COALESCE(starts_at, $3), updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(status)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, &a.ctx(), &format!("sale.{}", if status == "live" { "go_live" } else { "schedule" }), "sale",
        Some(id.to_string()), Some(json!({"status": s["status"]})),
        Some(json!({"status": status, "variants": rows.len(), "loss": losses, "confirmed_loss": losses > 0, "summary": check.summary}))).await?;
    let out = load(&mut tx, id).await?;
    tx.commit().await?;
    st.invalidate();
    Ok(Json(out))
}

async fn end(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(EDIT)?;
    let mut tx = st.db.begin().await?;
    let r = sqlx::query("UPDATE sales SET status = 'ended', ends_at = now(), updated_at = now() WHERE id = $1 AND status IN ('live','scheduled')")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if r.rows_affected() == 0 {
        return Err(AppError::Conflict("not_live", "This sale isn't live or scheduled".into()));
    }
    audit::record(&mut tx, &a.ctx(), "sale.end", "sale", Some(id.to_string()), None, Some(json!({"status": "ended"}))).await?;
    let out = load(&mut tx, id).await?;
    tx.commit().await?;
    st.invalidate();
    Ok(Json(out))
}

/// Background tick (every 30 s): scheduled → live at `starts_at`, live → ended at `ends_at`.
pub async fn tick(st: &AppState) -> AppResult<()> {
    let mut tx = st.db.begin().await?;
    let started: Vec<(Uuid,)> = sqlx::query_as(
        "UPDATE sales SET status = 'live', updated_at = now() WHERE status = 'scheduled' AND starts_at <= now()
           AND (ends_at IS NULL OR ends_at > now()) RETURNING id",
    )
    .fetch_all(&mut *tx)
    .await?;
    let ended: Vec<(Uuid,)> = sqlx::query_as(
        "UPDATE sales SET status = 'ended', updated_at = now() WHERE status IN ('live','scheduled') AND ends_at <= now() RETURNING id",
    )
    .fetch_all(&mut *tx)
    .await?;
    for (id,) in &started {
        audit::record(&mut tx, &AuditCtx::system(), "sale.go_live", "sale", Some(id.to_string()), None, Some(json!({"status": "live"}))).await?;
    }
    for (id,) in &ended {
        audit::record(&mut tx, &AuditCtx::system(), "sale.end", "sale", Some(id.to_string()), None, Some(json!({"status": "ended"}))).await?;
    }
    tx.commit().await?;
    if !started.is_empty() || !ended.is_empty() {
        st.invalidate();
    }
    Ok(())
}

async fn active(State(st): State<AppState>) -> AppResult<Json<Value>> {
    let row: Option<(String, Option<String>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT name, banner_text, ends_at FROM sales WHERE status = 'live' ORDER BY ends_at NULLS LAST, starts_at DESC LIMIT 1",
    )
    .fetch_optional(&st.db)
    .await?;
    Ok(Json(match row {
        Some((name, banner, ends)) => json!({ "live": true, "banner_text": banner, "slug": slugify(&name), "ends_at": ends }),
        None => json!({ "live": false, "banner_text": null, "slug": null, "ends_at": null }),
    }))
}

// ── smart picks ────────────────────────────────────────────────

#[derive(Deserialize)]
struct PicksQ {
    kind: Option<String>,
    n: Option<i64>,
    days: Option<i64>,
}

async fn smart_picks(State(st): State<AppState>, a: AdminUser, Query(q): Query<PicksQ>) -> AppResult<Json<Value>> {
    a.require(EDIT)?;
    let n = q.n.unwrap_or(5).clamp(1, 100);
    let days = q.days.unwrap_or(180).clamp(1, 3650);
    let (filter, order) = match q.kind.as_deref().unwrap_or("low_performers") {
        "dead_stock" => ("v.stock > 0 AND COALESCE(s.units_window, 0) = 0", "cash_tied DESC"),
        "overstock" => ("v.stock > 0 AND (COALESCE(s.units_90d,0) = 0 OR v.stock / (s.units_90d / 90.0) > $2)", "days_cover DESC NULLS FIRST"),
        "bottom_contribution" => ("true", "contribution ASC"),
        _ => ("v.stock > 0", "sell_through ASC, cash_tied DESC"),
    };
    let rows: Vec<(Uuid, Uuid, String, Value, String, i32, i64, f64, Option<f64>, i64, i64)> = sqlx::query_as(&format!(
        "WITH s AS (
            SELECT oi.variant_id,
                   sum(oi.qty) FILTER (WHERE o.created_at > now() - interval '90 days') AS units_90d,
                   sum(oi.qty) FILTER (WHERE o.created_at > now() - make_interval(days => $2::int)) AS units_window,
                   sum(round(oi.line * o.total_aud::numeric / NULLIF(o.total, 0) / 1.1) - COALESCE(oi.unit_cost_aud, 0) * oi.qty)
                       FILTER (WHERE o.created_at > now() - interval '90 days') AS contribution
            FROM order_items oi JOIN orders o ON o.id = oi.order_id
            WHERE o.status NOT IN ('pending','cancelled','refunded')
            GROUP BY oi.variant_id)
         SELECT v.id, p.id, p.title, v.options, v.sku, v.stock,
                COALESCE(s.units_90d, 0)::bigint,
                CASE WHEN COALESCE(s.units_90d,0) + GREATEST(v.stock,0) = 0 THEN 0
                     ELSE round(100.0 * COALESCE(s.units_90d,0) / (COALESCE(s.units_90d,0) + GREATEST(v.stock,0)), 1)::float8 END AS sell_through,
                CASE WHEN COALESCE(s.units_90d,0) = 0 THEN NULL ELSE round(v.stock / (s.units_90d / 90.0), 0)::float8 END AS days_cover,
                COALESCE(s.contribution, 0)::bigint AS contribution,
                (GREATEST(v.stock,0) * COALESCE(c.manual_cost_aud, c.avg_cost_aud, 0))::bigint AS cash_tied
         FROM variants v JOIN products p ON p.id = v.product_id
         LEFT JOIN s ON s.variant_id = v.id LEFT JOIN variant_costs c ON c.variant_id = v.id
         WHERE p.status = 'active' AND {filter}
         ORDER BY {order} LIMIT $1"
    ))
    .bind(n)
    .bind(days as i32)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| json!({
        "variant_id": r.0, "product_id": r.1, "product_title": r.2, "variant_label": variant_label(&r.3), "sku": r.4,
        "stock": r.5, "units_90d": r.6, "sell_through_pct": r.7, "days_cover": r.8, "contribution_aud": r.9, "cash_tied_aud": r.10,
    })).collect::<Vec<_>>() })))
}

// ── report ─────────────────────────────────────────────────────

async fn report(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(&["editor", "finance"])?;
    let (starts, ends): (Option<DateTime<Utc>>, Option<DateTime<Utc>>) =
        sqlx::query_as("SELECT starts_at, ends_at FROM sales WHERE id = $1").bind(id).fetch_optional(&st.db).await?.ok_or(AppError::NotFound)?;
    let start = starts.unwrap_or_else(Utc::now);
    let stop = ends.unwrap_or_else(Utc::now).min(Utc::now()).max(start);
    let line_aud = "round(oi.line * o.total_aud::numeric / NULLIF(o.total, 0))";
    let paid = "o.status NOT IN ('pending','cancelled','refunded')";
    let (rev, units, orders, margin): (i64, i64, i64, i64) = sqlx::query_as(&format!(
        "SELECT COALESCE(sum({line_aud}),0)::bigint, COALESCE(sum(oi.qty),0)::bigint, count(DISTINCT o.id),
                COALESCE(sum(round({line_aud} / 1.1) - COALESCE(oi.unit_cost_aud,0) * oi.qty),0)::bigint
         FROM order_items oi JOIN orders o ON o.id = oi.order_id WHERE oi.sale_id = $1 AND {paid}"
    ))
    .bind(id)
    .fetch_one(&st.db)
    .await?;
    let (p_rev, p_units, p_margin): (i64, i64, i64) = sqlx::query_as(&format!(
        "SELECT COALESCE(sum({line_aud}),0)::bigint, COALESCE(sum(oi.qty),0)::bigint,
                COALESCE(sum(round({line_aud} / 1.1) - COALESCE(oi.unit_cost_aud,0) * oi.qty),0)::bigint
         FROM order_items oi JOIN orders o ON o.id = oi.order_id
         WHERE oi.variant_id IN (SELECT variant_id FROM sale_variant_snapshot WHERE sale_id = $1)
           AND o.created_at >= $2 - interval '28 days' AND o.created_at < $2 AND {paid}"
    ))
    .bind(id)
    .bind(start)
    .fetch_one(&st.db)
    .await?;
    let by_day: Vec<(chrono::NaiveDate, i64, i64)> = sqlx::query_as(&format!(
        "SELECT o.created_at::date, COALESCE(sum({line_aud}),0)::bigint, COALESCE(sum(oi.qty),0)::bigint
         FROM order_items oi JOIN orders o ON o.id = oi.order_id WHERE oi.sale_id = $1 AND {paid} GROUP BY 1 ORDER BY 1"
    ))
    .bind(id)
    .fetch_all(&st.db)
    .await?;
    let top: Vec<(String, i64, i64, i64)> = sqlx::query_as(&format!(
        "SELECT p.title, sum(oi.qty)::bigint, COALESCE(sum({line_aud}),0)::bigint,
                COALESCE(sum(round({line_aud} / 1.1) - COALESCE(oi.unit_cost_aud,0) * oi.qty),0)::bigint
         FROM order_items oi JOIN orders o ON o.id = oi.order_id JOIN variants v ON v.id = oi.variant_id JOIN products p ON p.id = v.product_id
         WHERE oi.sale_id = $1 AND {paid} GROUP BY p.title ORDER BY 3 DESC LIMIT 10"
    ))
    .bind(id)
    .fetch_all(&st.db)
    .await?;
    // Uplift on a per-day basis (sale window vs the 28 days before).
    let sale_days = ((stop - start).num_seconds() as f64 / 86400.0).max(1.0);
    let uplift = if p_rev > 0 { ((rev as f64 / sale_days) / (p_rev as f64 / 28.0) - 1.0) * 100.0 } else { 0.0 };
    let ex = (rev as f64 / 1.1).round();
    Ok(Json(json!({
        "revenue_aud": rev, "units": units, "orders": orders, "margin_aud": margin,
        "margin_pct": if ex > 0.0 { (margin as f64 / ex * 1000.0).round() / 10.0 } else { 0.0 },
        "prior_4wk": { "revenue_aud": p_rev, "units": p_units, "margin_aud": p_margin },
        "uplift_pct": (uplift * 10.0).round() / 10.0,
        "by_day": by_day.iter().map(|d| json!({"date": d.0, "revenue_aud": d.1, "units": d.2})).collect::<Vec<_>>(),
        "top": top.iter().map(|t| json!({"product_title": t.0, "units": t.1, "revenue_aud": t.2, "margin_aud": t.3})).collect::<Vec<_>>(),
    })))
}

// ── variant search (sale targets, PO lines) ────────────────────

#[derive(Deserialize)]
struct VarQ {
    q: Option<String>,
}

async fn variants_search(State(st): State<AppState>, a: AdminUser, Query(q): Query<VarQ>) -> AppResult<Json<Value>> {
    a.require(&["editor", "finance", "fulfilment"])?;
    let like = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| format!("%{}%", s.replace('%', "")));
    let rows: Vec<(Uuid, String, Value, String)> = sqlx::query_as(
        "SELECT v.id, v.sku, v.options, p.title FROM variants v JOIN products p ON p.id = v.product_id
         WHERE ($1::text IS NULL OR v.sku ILIKE $1 OR p.title ILIKE $1) ORDER BY p.title, v.position LIMIT 50",
    )
    .bind(like)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| json!({
        "variant_id": r.0, "sku": r.1, "label": variant_label(&r.2), "product_title": r.3
    })).collect::<Vec<_>>() })))
}
