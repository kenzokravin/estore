//! Inventory (FINANCE.md): stock levels, adjustments, movements, dead stock, suppliers, purchase orders
//! with landed-cost weighted average on receive.

use axum::{
    extract::{Path, Query, State},
    routing::{get, post, put},
    Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{de::IgnoredAny, Deserialize};
use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use super::ok;
use crate::{
    audit,
    auth::AdminUser,
    error::{AppError, AppResult},
    ledger,
    state::AppState,
    stock::{self, Move},
};

/// Read: finance + fulfilment. Write stock: fulfilment. Suppliers/POs write: finance.
const READ: &[&str] = &["finance", "fulfilment"];
const STOCK_WRITE: &[&str] = &["fulfilment"];
const PO_WRITE: &[&str] = &["finance"];

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/inventory", get(list))
        .route("/inventory/adjust", post(adjust))
        .route("/inventory/movements", get(movements))
        .route("/inventory/dead-stock", get(dead_stock))
        .route("/inventory/{variant_id}", put(update_row))
        .route("/suppliers", get(list_suppliers).post(create_supplier))
        .route("/suppliers/{id}", get(get_supplier).put(update_supplier).delete(delete_supplier))
        .route("/purchase-orders", get(list_pos).post(create_po))
        .route("/purchase-orders/{id}", get(get_po).put(update_po))
        .route("/purchase-orders/{id}/order", post(order_po))
        .route("/purchase-orders/{id}/receive", post(receive_po))
        .route("/purchase-orders/{id}/cancel", post(cancel_po))
}

// ── stock ──────────────────────────────────────────────────────

const ROW_SQL: &str = "
    SELECT v.id AS variant_id, p.id AS product_id, p.title AS product_title, v.options, v.sku, v.stock,
           v.low_stock_threshold AS threshold, COALESCE(c.avg_cost_aud, 0) AS avg_cost_aud, c.manual_cost_aud,
           (GREATEST(v.stock, 0) * COALESCE(c.manual_cost_aud, c.avg_cost_aud, 0))::bigint AS value_aud,
           COALESCE(s.units, 0)::bigint AS units_30d
    FROM variants v JOIN products p ON p.id = v.product_id
    LEFT JOIN variant_costs c ON c.variant_id = v.id
    LEFT JOIN (SELECT oi.variant_id, sum(oi.qty) AS units FROM order_items oi JOIN orders o ON o.id = oi.order_id
               WHERE o.created_at > now() - interval '30 days' AND o.status NOT IN ('pending','cancelled')
               GROUP BY oi.variant_id) s ON s.variant_id = v.id";

type Row = (Uuid, Uuid, String, Value, String, i32, i32, i64, Option<i64>, i64, i64);

fn label(options: &Value) -> String {
    options.as_object().map(|o| o.values().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" / ")).unwrap_or_default()
}

fn row_json(r: &Row) -> Value {
    let days_cover = (r.10 > 0).then(|| ((r.5.max(0) as f64) / (r.10 as f64 / 30.0)).round() as i64);
    json!({
        "variant_id": r.0, "product_id": r.1, "product_title": r.2, "variant_label": label(&r.3), "sku": r.4,
        "stock": r.5, "threshold": r.6, "avg_cost_aud": r.7, "manual_cost_aud": r.8, "value_aud": r.9,
        "units_30d": r.10, "days_cover": days_cover, "low": r.5 <= r.6,
    })
}

async fn one_row(conn: &mut PgConnection, id: Uuid) -> AppResult<Value> {
    let r: Row = sqlx::query_as(&format!("{ROW_SQL} WHERE v.id = $1")).bind(id).fetch_optional(conn).await?.ok_or(AppError::NotFound)?;
    Ok(row_json(&r))
}

#[derive(Deserialize)]
struct ListQ {
    q: Option<String>,
    low: Option<bool>,
}

async fn list(State(st): State<AppState>, a: AdminUser, Query(q): Query<ListQ>) -> AppResult<Json<Value>> {
    a.require(READ)?;
    let like = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| format!("%{}%", s.replace('%', "")));
    let rows: Vec<Row> = sqlx::query_as(&format!(
        "{ROW_SQL} WHERE ($1::text IS NULL OR v.sku ILIKE $1 OR p.title ILIKE $1)
           AND (NOT $2 OR v.stock <= v.low_stock_threshold)
         ORDER BY (v.stock <= v.low_stock_threshold) DESC, p.title, v.position LIMIT 1000"
    ))
    .bind(like)
    .bind(q.low.unwrap_or(false))
    .fetch_all(&st.db)
    .await?;
    let units: i64 = rows.iter().map(|r| r.5.max(0) as i64).sum();
    let value: i64 = rows.iter().map(|r| r.9).sum();
    let low = rows.iter().filter(|r| r.5 <= r.6).count();
    Ok(Json(json!({
        "items": rows.iter().map(row_json).collect::<Vec<_>>(),
        "totals": { "units": units, "value_aud": value, "low_count": low },
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RowIn {
    threshold: Option<i32>,
    #[serde(default, deserialize_with = "double_option")]
    manual_cost_aud: Option<Option<i64>>,
}

/// Distinguish absent (`None`) from explicit null (`Some(None)`).
fn double_option<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<i64>>, D::Error> {
    Ok(Some(Option::deserialize(d)?))
}

async fn update_row(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<RowIn>) -> AppResult<Json<Value>> {
    a.require(STOCK_WRITE)?;
    let mut tx = st.db.begin().await?;
    let before = one_row(&mut tx, id).await?;
    if let Some(t) = b.threshold {
        if t < 0 {
            return Err(AppError::bad("invalid_threshold", "Threshold must be ≥ 0"));
        }
        sqlx::query("UPDATE variants SET low_stock_threshold = $2 WHERE id = $1").bind(id).bind(t).execute(&mut *tx).await?;
    }
    if let Some(mc) = b.manual_cost_aud {
        if mc.is_some_and(|c| c < 0) {
            return Err(AppError::bad("invalid_cost", "Cost must be ≥ 0"));
        }
        sqlx::query(
            "INSERT INTO variant_costs (variant_id, manual_cost_aud) VALUES ($1,$2)
             ON CONFLICT (variant_id) DO UPDATE SET manual_cost_aud = EXCLUDED.manual_cost_aud, updated_at = now()",
        )
        .bind(id)
        .bind(mc)
        .execute(&mut *tx)
        .await?;
    }
    let after = one_row(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "inventory.update", "variant", Some(id.to_string()), Some(before), Some(after.clone())).await?;
    tx.commit().await?;
    Ok(Json(after))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdjustIn {
    variant_id: Uuid,
    qty: i32,
    reason: String,
    note: String,
}

async fn adjust(State(st): State<AppState>, a: AdminUser, Json(b): Json<AdjustIn>) -> AppResult<Json<Value>> {
    a.require(STOCK_WRITE)?;
    if !["adjust", "damage", "count"].contains(&b.reason.as_str()) {
        return Err(AppError::bad("invalid_reason", "Reason must be adjust, damage or count"));
    }
    if b.note.trim().is_empty() {
        return Err(AppError::bad("note_required", "Add a note explaining the adjustment"));
    }
    if b.qty == 0 || b.qty.abs() > 100_000 {
        return Err(AppError::bad("invalid_qty", "Quantity must be non-zero"));
    }
    let mut tx = st.db.begin().await?;
    let before = one_row(&mut tx, b.variant_id).await?;
    let cost = stock::unit_costs(&mut tx, &[b.variant_id]).await?.get(&b.variant_id).copied().unwrap_or(0);
    stock::apply(
        &mut tx,
        Move {
            variant_id: b.variant_id,
            qty: b.qty,
            reason: &b.reason,
            ref_type: Some("manual"),
            ref_id: None,
            unit_cost_aud: Some(cost),
            note: Some(b.note.trim()),
            actor: &a.email,
        },
    )
    .await?;
    // Shrinkage / found stock hits inventory value (book it through COGS).
    let value = cost * b.qty as i64;
    ledger::post(&mut tx, "stock_adjust", &b.variant_id.to_string(), None, b.note.trim(),
        &[(ledger::INVENTORY, value), (ledger::COGS, -value)]).await?;
    let after = one_row(&mut tx, b.variant_id).await?;
    audit::record(&mut tx, &a.ctx(), "inventory.adjust", "variant", Some(b.variant_id.to_string()), Some(before),
        Some(json!({"qty": b.qty, "reason": b.reason, "note": b.note, "stock": after["stock"]}))).await?;
    tx.commit().await?;
    st.invalidate();
    Ok(Json(after))
}

#[derive(Deserialize)]
struct MovQ {
    variant_id: Option<Uuid>,
    reason: Option<String>,
    page: Option<i64>,
}

async fn movements(State(st): State<AppState>, a: AdminUser, Query(q): Query<MovQ>) -> AppResult<Json<Value>> {
    a.require(READ)?;
    let per = 50i64;
    let page = q.page.unwrap_or(1).max(1);
    let rows: Vec<(Value, i64)> = sqlx::query_as(
        "SELECT jsonb_build_object('id', m.id, 'at', m.at, 'sku', v.sku, 'product_title', p.title, 'options', v.options,
                'qty', m.qty, 'reason', m.reason, 'ref_type', m.ref_type, 'ref_id', m.ref_id, 'unit_cost_aud', m.unit_cost_aud,
                'actor', m.actor, 'note', m.note), count(*) OVER ()
         FROM stock_movements m JOIN variants v ON v.id = m.variant_id JOIN products p ON p.id = v.product_id
         WHERE ($1::uuid IS NULL OR m.variant_id = $1) AND ($2::text IS NULL OR m.reason = $2)
         ORDER BY m.at DESC, m.id DESC LIMIT $3 OFFSET $4",
    )
    .bind(q.variant_id)
    .bind(q.reason.as_deref().filter(|s| !s.is_empty()))
    .bind(per)
    .bind((page - 1) * per)
    .fetch_all(&st.db)
    .await?;
    let total = rows.first().map(|r| r.1).unwrap_or(0);
    let items: Vec<Value> = rows
        .into_iter()
        .map(|(mut v, _)| {
            v["variant_label"] = json!(label(&v["options"]));
            if let Some(o) = v.as_object_mut() {
                o.remove("options");
            }
            v
        })
        .collect();
    Ok(Json(json!({ "items": items, "total": total })))
}

#[derive(Deserialize)]
struct DeadQ {
    days: Option<i64>,
}

async fn dead_stock(State(st): State<AppState>, a: AdminUser, Query(q): Query<DeadQ>) -> AppResult<Json<Value>> {
    a.require(READ)?;
    let days = q.days.unwrap_or(90).clamp(1, 3650) as i32;
    let rows: Vec<(Uuid, String, String, Value, i32, Option<DateTime<Utc>>, i64, i64)> = sqlx::query_as(
        "SELECT v.id, v.sku, p.title, v.options, v.stock, ls.last_sale,
                COALESCE(c.manual_cost_aud, c.avg_cost_aud, 0),
                (GREATEST(v.stock,0) * COALESCE(c.manual_cost_aud, c.avg_cost_aud, 0))::bigint
         FROM variants v JOIN products p ON p.id = v.product_id
         LEFT JOIN variant_costs c ON c.variant_id = v.id
         LEFT JOIN LATERAL (SELECT max(o.created_at) AS last_sale FROM order_items oi JOIN orders o ON o.id = oi.order_id
                            WHERE oi.variant_id = v.id AND o.status NOT IN ('pending','cancelled')) ls ON true
         WHERE v.stock > 0 AND (ls.last_sale IS NULL OR ls.last_sale < now() - make_interval(days => $1))
         ORDER BY 8 DESC",
    )
    .bind(days)
    .fetch_all(&st.db)
    .await?;
    let total: i64 = rows.iter().map(|r| r.7).sum();
    Ok(Json(json!({
        "items": rows.iter().map(|r| json!({
            "variant_id": r.0, "sku": r.1, "product_title": r.2, "variant_label": label(&r.3), "stock": r.4,
            "last_sale_at": r.5, "avg_cost_aud": r.6, "cash_tied_aud": r.7,
        })).collect::<Vec<_>>(),
        "total_cash_aud": total,
    })))
}

// ── suppliers ──────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SupplierIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "created_at")]
    _created_at: Option<IgnoredAny>,
    name: String,
    contact: Option<String>,
    email: Option<String>,
    #[serde(default = "aud")]
    currency: String,
    lead_days: Option<i32>,
}

fn aud() -> String {
    "AUD".into()
}

async fn supplier_json(conn: &mut PgConnection, id: Uuid) -> AppResult<Value> {
    let (v,): (Value,) = sqlx::query_as("SELECT to_jsonb(s) FROM suppliers s WHERE id = $1")
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(v)
}

async fn list_suppliers(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require(READ)?;
    let rows: Vec<(Value,)> = sqlx::query_as("SELECT to_jsonb(s) FROM suppliers s ORDER BY name").fetch_all(&st.db).await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn get_supplier(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(READ)?;
    let mut c = st.db.acquire().await?;
    Ok(Json(supplier_json(&mut c, id).await?))
}

fn check_supplier(s: &SupplierIn) -> AppResult<String> {
    let cur = s.currency.trim().to_ascii_uppercase();
    if s.name.trim().is_empty() || cur.len() != 3 {
        return Err(AppError::bad("invalid_supplier", "Name and a 3-letter currency are required"));
    }
    Ok(cur)
}

async fn create_supplier(State(st): State<AppState>, a: AdminUser, Json(s): Json<SupplierIn>) -> AppResult<Json<Value>> {
    a.require(PO_WRITE)?;
    let cur = check_supplier(&s)?;
    let mut tx = st.db.begin().await?;
    let (id,): (Uuid,) = sqlx::query_as("INSERT INTO suppliers (name, contact, email, currency, lead_days) VALUES ($1,$2,$3,$4,$5) RETURNING id")
        .bind(s.name.trim())
        .bind(&s.contact)
        .bind(&s.email)
        .bind(&cur)
        .bind(s.lead_days)
        .fetch_one(&mut *tx)
        .await?;
    let after = supplier_json(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "supplier.create", "supplier", Some(id.to_string()), None, Some(after.clone())).await?;
    tx.commit().await?;
    Ok(Json(after))
}

async fn update_supplier(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(s): Json<SupplierIn>) -> AppResult<Json<Value>> {
    a.require(PO_WRITE)?;
    let cur = check_supplier(&s)?;
    let mut tx = st.db.begin().await?;
    let before = supplier_json(&mut tx, id).await?;
    sqlx::query("UPDATE suppliers SET name=$2, contact=$3, email=$4, currency=$5, lead_days=$6 WHERE id=$1")
        .bind(id)
        .bind(s.name.trim())
        .bind(&s.contact)
        .bind(&s.email)
        .bind(&cur)
        .bind(s.lead_days)
        .execute(&mut *tx)
        .await?;
    let after = supplier_json(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "supplier.update", "supplier", Some(id.to_string()), Some(before), Some(after.clone())).await?;
    tx.commit().await?;
    Ok(Json(after))
}

async fn delete_supplier(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(PO_WRITE)?;
    let mut tx = st.db.begin().await?;
    let before = supplier_json(&mut tx, id).await?;
    let (pos,): (i64,) = sqlx::query_as("SELECT count(*) FROM purchase_orders WHERE supplier_id = $1").bind(id).fetch_one(&mut *tx).await?;
    if pos > 0 {
        return Err(AppError::Conflict("in_use", "This supplier has purchase orders".into()));
    }
    sqlx::query("DELETE FROM suppliers WHERE id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), "supplier.delete", "supplier", Some(id.to_string()), Some(before), None).await?;
    tx.commit().await?;
    Ok(ok())
}

// ── purchase orders ────────────────────────────────────────────

pub async fn po_json(conn: &mut PgConnection, id: Uuid) -> AppResult<Value> {
    let (mut v,): (Value,) = sqlx::query_as(
        "SELECT to_jsonb(po) - 'created_at' || jsonb_build_object('supplier_name', s.name)
         FROM purchase_orders po JOIN suppliers s ON s.id = po.supplier_id WHERE po.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(AppError::NotFound)?;
    let items: Vec<(Uuid, Uuid, String, Value, i32, i32, i64)> = sqlx::query_as(
        "SELECT i.id, i.variant_id, v.sku, v.options, i.qty_ordered, i.qty_received, i.unit_cost
         FROM purchase_order_items i JOIN variants v ON v.id = i.variant_id WHERE i.po_id = $1 ORDER BY v.sku",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    v["items"] = json!(items.iter().map(|i| json!({
        "id": i.0, "variant_id": i.1, "sku": i.2, "label": label(&i.3), "qty_ordered": i.4, "qty_received": i.5, "unit_cost": i.6
    })).collect::<Vec<_>>());
    Ok(v)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PoItemIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "sku")]
    _sku: Option<IgnoredAny>,
    #[serde(default, rename = "label")]
    _label: Option<IgnoredAny>,
    #[serde(default, rename = "qty_received")]
    _qty_received: Option<IgnoredAny>,
    variant_id: Uuid,
    qty_ordered: i32,
    unit_cost: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PoIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "number")]
    _number: Option<IgnoredAny>,
    #[serde(default, rename = "supplier_name")]
    _supplier_name: Option<IgnoredAny>,
    #[serde(default, rename = "status")]
    _status: Option<IgnoredAny>,
    #[serde(default, rename = "ordered_at")]
    _ordered_at: Option<IgnoredAny>,
    supplier_id: Uuid,
    currency: String,
    fx_to_aud: f64,
    #[serde(default)]
    freight: i64,
    #[serde(default)]
    duty: i64,
    #[serde(default)]
    other_costs: i64,
    expected_at: Option<NaiveDate>,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    items: Vec<PoItemIn>,
}

fn check_po(p: &PoIn) -> AppResult<String> {
    let cur = p.currency.trim().to_ascii_uppercase();
    if cur.len() != 3 || !(p.fx_to_aud > 0.0 && p.fx_to_aud < 10_000.0) {
        return Err(AppError::bad("invalid_po", "Currency and a positive FX rate are required"));
    }
    if p.freight < 0 || p.duty < 0 || p.other_costs < 0 || p.items.iter().any(|i| i.qty_ordered <= 0 || i.unit_cost < 0) {
        return Err(AppError::bad("invalid_po", "Quantities must be positive and costs ≥ 0"));
    }
    Ok(cur)
}

async fn write_items(conn: &mut PgConnection, id: Uuid, p: &PoIn) -> AppResult<()> {
    sqlx::query("DELETE FROM purchase_order_items WHERE po_id = $1").bind(id).execute(&mut *conn).await?;
    for i in &p.items {
        sqlx::query("INSERT INTO purchase_order_items (po_id, variant_id, qty_ordered, unit_cost) VALUES ($1,$2,$3,$4)")
            .bind(id)
            .bind(i.variant_id)
            .bind(i.qty_ordered)
            .bind(i.unit_cost)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn list_pos(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require(READ)?;
    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT jsonb_build_object('id', po.id, 'number', po.number, 'supplier_name', s.name, 'status', po.status,
                'currency', po.currency, 'ordered_at', po.ordered_at, 'expected_at', po.expected_at,
                'total', (SELECT COALESCE(sum(qty_ordered * unit_cost), 0) FROM purchase_order_items WHERE po_id = po.id))
         FROM purchase_orders po JOIN suppliers s ON s.id = po.supplier_id ORDER BY po.created_at DESC LIMIT 100",
    )
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn get_po(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(READ)?;
    let mut c = st.db.acquire().await?;
    Ok(Json(po_json(&mut c, id).await?))
}

async fn create_po(State(st): State<AppState>, a: AdminUser, Json(p): Json<PoIn>) -> AppResult<Json<Value>> {
    a.require(PO_WRITE)?;
    let cur = check_po(&p)?;
    let mut tx = st.db.begin().await?;
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO purchase_orders (supplier_id, currency, fx_to_aud, freight, duty, other_costs, expected_at, notes)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
    )
    .bind(p.supplier_id)
    .bind(&cur)
    .bind(p.fx_to_aud)
    .bind(p.freight)
    .bind(p.duty)
    .bind(p.other_costs)
    .bind(p.expected_at)
    .bind(&p.notes)
    .fetch_one(&mut *tx)
    .await?;
    write_items(&mut tx, id, &p).await?;
    let after = po_json(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "purchase_order.create", "purchase_order", Some(id.to_string()), None, Some(after)).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id })))
}

async fn update_po(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(p): Json<PoIn>) -> AppResult<Json<Value>> {
    a.require(PO_WRITE)?;
    let cur = check_po(&p)?;
    let mut tx = st.db.begin().await?;
    let before = po_json(&mut tx, id).await?;
    if before["status"] != "draft" {
        return Err(AppError::Conflict("not_editable", "Only draft purchase orders can be edited".into()));
    }
    sqlx::query(
        "UPDATE purchase_orders SET supplier_id=$2, currency=$3, fx_to_aud=$4, freight=$5, duty=$6, other_costs=$7, expected_at=$8, notes=$9 WHERE id=$1",
    )
    .bind(id)
    .bind(p.supplier_id)
    .bind(&cur)
    .bind(p.fx_to_aud)
    .bind(p.freight)
    .bind(p.duty)
    .bind(p.other_costs)
    .bind(p.expected_at)
    .bind(&p.notes)
    .execute(&mut *tx)
    .await?;
    write_items(&mut tx, id, &p).await?;
    let after = po_json(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "purchase_order.update", "purchase_order", Some(id.to_string()), Some(before), Some(after)).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id })))
}

async fn transition(st: &AppState, a: &AdminUser, id: Uuid, from: &[&str], to: &str, action: &str) -> AppResult<Value> {
    a.require(PO_WRITE)?;
    let mut tx = st.db.begin().await?;
    let before = po_json(&mut tx, id).await?;
    if !from.contains(&before["status"].as_str().unwrap_or_default()) {
        return Err(AppError::Conflict("bad_transition", format!("Can't move a {} PO to {to}", before["status"])));
    }
    if to == "ordered" && before["items"].as_array().is_none_or(|i| i.is_empty()) {
        return Err(AppError::unprocessable("no_items", "Add at least one line first"));
    }
    sqlx::query("UPDATE purchase_orders SET status = $2, ordered_at = CASE WHEN $2 = 'ordered' THEN now() ELSE ordered_at END WHERE id = $1")
        .bind(id)
        .bind(to)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, &a.ctx(), action, "purchase_order", Some(id.to_string()), Some(json!({"status": before["status"]})),
        Some(json!({"status": to}))).await?;
    let out = po_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(out)
}

async fn order_po(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    Ok(Json(transition(&st, &a, id, &["draft"], "ordered", "purchase_order.order").await?))
}

async fn cancel_po(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    Ok(Json(transition(&st, &a, id, &["draft", "ordered"], "cancelled", "purchase_order.cancel").await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReceiveLine {
    item_id: Uuid,
    qty: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReceiveIn {
    lines: Vec<ReceiveLine>,
}

/// Receive (partial or full): landed cost per unit → weighted average, stock movement, ledger (inventory ← bank).
async fn receive_po(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<ReceiveIn>) -> AppResult<Json<Value>> {
    a.require(&["finance", "fulfilment"])?;
    let mut tx = st.db.begin().await?;
    let (status, currency, fx_rate, freight, duty, other, number): (String, String, f64, i64, i64, i64, String) = sqlx::query_as(
        "SELECT status, currency, fx_to_aud, freight, duty, other_costs, number FROM purchase_orders WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    if status != "ordered" && status != "partial" {
        return Err(AppError::unprocessable("not_receivable", "Mark the PO as ordered before receiving"));
    }
    let items: Vec<(Uuid, Uuid, i32, i32, i64)> = sqlx::query_as(
        "SELECT id, variant_id, qty_ordered, qty_received, unit_cost FROM purchase_order_items WHERE po_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let goods: i64 = items.iter().map(|i| i.4 * i.2 as i64).sum();
    let extras = freight + duty + other;
    let mut total_value = 0i64;
    let mut received = vec![];
    // Duplicate lines would each pass the outstanding check against the same snapshot (over-receive).
    let mut lines: Vec<&ReceiveLine> = b.lines.iter().filter(|l| l.qty != 0).collect();
    let mut seen = std::collections::HashSet::new();
    if !lines.iter().all(|l| seen.insert(l.item_id)) {
        return Err(AppError::bad("invalid_line", "Each PO line can appear once"));
    }
    // Lock variants in id order, like order creation, so concurrent receives/orders can't deadlock.
    lines.sort_by_key(|l| items.iter().find(|i| i.0 == l.item_id).map(|i| i.1));
    for line in lines {
        let Some(it) = items.iter().find(|i| i.0 == line.item_id) else {
            return Err(AppError::bad("invalid_line", "Unknown PO line"));
        };
        if line.qty < 0 || line.qty > it.2 - it.3 {
            return Err(AppError::unprocessable("over_receive", format!("Only {} outstanding on one line", it.2 - it.3)));
        }
        let landed = stock::landed_unit_aud(it.4, it.2 as i64, goods, extras, fx_rate, &currency);
        // Weighted average against current on-hand stock, locked.
        let (on_hand,): (i32,) = sqlx::query_as("SELECT stock FROM variants WHERE id = $1 FOR UPDATE").bind(it.1).fetch_one(&mut *tx).await?;
        let old_avg: i64 = sqlx::query_as::<_, (i64,)>("SELECT avg_cost_aud FROM variant_costs WHERE variant_id = $1")
            .bind(it.1)
            .fetch_optional(&mut *tx)
            .await?
            .map(|r| r.0)
            .unwrap_or(0);
        let avg = stock::weighted_avg(on_hand as i64, old_avg, line.qty as i64, landed);
        sqlx::query(
            "INSERT INTO variant_costs (variant_id, avg_cost_aud) VALUES ($1,$2)
             ON CONFLICT (variant_id) DO UPDATE SET avg_cost_aud = EXCLUDED.avg_cost_aud, updated_at = now()",
        )
        .bind(it.1)
        .bind(avg)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE purchase_order_items SET qty_received = qty_received + $2 WHERE id = $1")
            .bind(it.0)
            .bind(line.qty)
            .execute(&mut *tx)
            .await?;
        stock::apply(
            &mut tx,
            Move {
                variant_id: it.1,
                qty: line.qty,
                reason: "po_receive",
                ref_type: Some("purchase_order"),
                ref_id: Some(number.clone()),
                unit_cost_aud: Some(landed),
                note: None,
                actor: &a.email,
            },
        )
        .await?;
        total_value += landed * line.qty as i64;
        received.push(json!({"item_id": it.0, "qty": line.qty, "landed_aud": landed, "new_avg_aud": avg}));
    }
    if received.is_empty() {
        return Err(AppError::bad("nothing_received", "Enter at least one quantity"));
    }
    let (outstanding,): (i64,) = sqlx::query_as("SELECT COALESCE(sum(qty_ordered - qty_received), 0)::bigint FROM purchase_order_items WHERE po_id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    let new_status = if outstanding == 0 { "received" } else { "partial" };
    sqlx::query("UPDATE purchase_orders SET status = $2 WHERE id = $1").bind(id).bind(new_status).execute(&mut *tx).await?;
    // Supplier is paid outside Stripe: inventory up, bank down (no AP ledger yet).
    ledger::post(&mut tx, "purchase_order", &id.to_string(), None, &format!("{number} received"),
        &[(ledger::INVENTORY, total_value), (ledger::BANK, -total_value)]).await?;
    audit::record(&mut tx, &a.ctx(), "purchase_order.receive", "purchase_order", Some(id.to_string()),
        Some(json!({"status": status})), Some(json!({"status": new_status, "lines": received, "value_aud": total_value}))).await?;
    let out = po_json(&mut tx, id).await?;
    tx.commit().await?;
    st.invalidate();
    Ok(Json(out))
}
