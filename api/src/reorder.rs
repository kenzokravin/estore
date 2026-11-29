//! Operator reordering (PLAN 53): saved order lists → review (re-priced, stock + MOQ checked,
//! alternatives for unavailable lines) → confirm → on-session PaymentIntent with the org's saved method,
//! or a Net-terms invoice.
//!
//! Crash/retry safety mirrors the invoice path:
//! 1. one `reorder_attempts` row per (customer, idempotency key) — a retried click replays the outcome;
//! 2. the order is committed first through `orders::create` (stock locked in id order, reserved, audited)
//!    as `pending` (card/BECS) or `pending_invoice`, no revenue booked;
//! 3. Stripe calls carry keys derived from the order id (`reorder-<order>-pi`);
//! 4. success → `paid` + ledger in one tx (`finalize`); decline → `failed`, stock released (`fail`).
//!    3DS → the client runs `handleNextAction` then calls `/complete`; webhooks finalize too (idempotent).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    audit::{self, AuditCtx},
    auth::Customer,
    cart::{self, CartView, PricedCart},
    catalog::{self, Pricing},
    error::{AppError, AppResult},
    money::{self, Money},
    orders::{self, NewItem, NewOrder},
    payment_methods::{self, Owner},
    settings,
    state::AppState,
    stripe::{self, kv, Form},
};

pub const MAX_LINES: usize = 500;
pub const MAX_QTY: i32 = 10_000;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
pub struct Want {
    pub variant_id: Uuid,
    pub qty: i32,
}

/// Lines of a past order of this org (S9: `org_id` scoped — another org's order is a 404).
pub async fn from_order(db: &PgPool, org: Uuid, order_id: Uuid) -> AppResult<(Vec<Want>, HashMap<Uuid, i64>)> {
    let rows: Vec<(Option<Uuid>, i32, i64)> = sqlx::query_as(
        "SELECT oi.variant_id, oi.qty, oi.unit FROM order_items oi JOIN orders o ON o.id = oi.order_id
         WHERE o.id = $1 AND o.org_id = $2 ORDER BY oi.id",
    )
    .bind(order_id)
    .bind(org)
    .fetch_all(db)
    .await?;
    if rows.is_empty() {
        return Err(AppError::NotFound);
    }
    let mut was = HashMap::new();
    let mut wants: Vec<Want> = vec![];
    for (vid, qty, unit) in rows.into_iter().filter_map(|(v, q, u)| v.map(|v| (v, q, u))) {
        was.insert(vid, unit);
        match wants.iter_mut().find(|w| w.variant_id == vid) {
            Some(w) => w.qty = (w.qty + qty).min(MAX_QTY),
            None => wants.push(Want { variant_id: vid, qty: qty.min(MAX_QTY) }),
        }
    }
    Ok((wants, was))
}

/// Items of a saved list of this org (S9).
pub async fn from_list(db: &PgPool, org: Uuid, list_id: Uuid) -> AppResult<Vec<Want>> {
    let found: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM order_lists WHERE id = $1 AND org_id = $2").bind(list_id).bind(org).fetch_optional(db).await?;
    found.ok_or(AppError::NotFound)?;
    let rows: Vec<(Uuid, i32)> = sqlx::query_as(
        "SELECT i.variant_id, i.qty FROM order_list_items i JOIN variants v ON v.id = i.variant_id
         WHERE i.list_id = $1 ORDER BY v.sku",
    )
    .bind(list_id)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|(variant_id, qty)| Want { variant_id, qty }).collect())
}

/// Clamp / merge client-sent lines (S1: only ids + integer qty are trusted).
pub fn normalize(lines: &[Want]) -> AppResult<Vec<Want>> {
    if lines.len() > MAX_LINES {
        return Err(AppError::bad("too_many_lines", format!("Up to {MAX_LINES} lines per order")));
    }
    let mut out: Vec<Want> = vec![];
    for l in lines {
        if !(0..=MAX_QTY).contains(&l.qty) {
            return Err(AppError::bad("invalid_qty", format!("Quantities must be between 1 and {MAX_QTY}")));
        }
        if l.qty == 0 {
            continue;
        }
        match out.iter_mut().find(|w| w.variant_id == l.variant_id) {
            Some(w) => w.qty = (w.qty + l.qty).min(MAX_QTY),
            None => out.push(*l),
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
pub struct Alt {
    pub variant_id: Uuid,
    pub sku: String,
    pub options: Value,
    pub stock: i32,
    pub unit: Money,
    pub moq: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReviewLine {
    pub variant_id: Uuid,
    pub product_id: Option<Uuid>,
    pub product_slug: Option<String>,
    pub title: String,
    pub sku: Option<String>,
    pub options: Value,
    pub qty: i32,
    pub stock: i32,
    pub moq: i32,
    pub unit: Option<Money>,
    pub line: Option<Money>,
    /// Unit price on the source order (re-pricing shows the change).
    pub was: Option<Money>,
    pub on_sale: bool,
    /// ok | below_moq | insufficient_stock | out_of_stock | unavailable
    pub status: &'static str,
    pub message: Option<String>,
    pub alternatives: Vec<Alt>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Review {
    pub currency: &'static str,
    pub lines: Vec<ReviewLine>,
    pub subtotal: Money,
    pub shipping: Money,
    pub total: Money,
    pub units: i64,
    pub ok: bool,
}

/// Re-price `wants` at today's effective price for the org (contract / % / sale — `money::effective`
/// via `Pricing`) and check stock + MOQ. Fixed number of queries regardless of line count (no N+1).
pub async fn review(db: &PgPool, org: Uuid, wants: &[Want], was: &HashMap<Uuid, i64>) -> AppResult<(Review, Pricing, Vec<cart::PricedLine>)> {
    let items: Vec<(Uuid, Uuid, i32)> = wants.iter().map(|w| (w.variant_id, w.variant_id, w.qty)).collect();
    let (priced, pricing) = cart::price_lines(db, &items, money::BASE, Some(org)).await?;
    // Variants that didn't price (archived/draft product or deleted variant) + every sibling variant for alternatives.
    let ids: Vec<Uuid> = wants.iter().map(|w| w.variant_id).collect();
    let raw = catalog::variant_rows(db, &ids).await?;
    let pids: Vec<Uuid> = raw.iter().map(|v| v.product_id).collect();
    let products: Vec<(Uuid, String, String, bool)> =
        sqlx::query_as("SELECT id, slug, title, status = 'active' FROM products WHERE id = ANY($1)").bind(&pids).fetch_all(db).await?;
    let siblings = catalog::variants_for(db, &pids).await?;
    let mut sib_pricing = pricing.clone();
    let sib_ids: Vec<Uuid> = siblings.iter().map(|v| v.id).collect();
    sib_pricing.preload(db, &sib_ids).await?;

    let mut lines = vec![];
    let mut kept: Vec<cart::PricedLine> = vec![];
    for w in wants {
        let p = priced.iter().find(|(id, _, _)| *id == w.variant_id);
        let rv = raw.iter().find(|v| v.id == w.variant_id);
        let product = rv.and_then(|v| products.iter().find(|p| p.0 == v.product_id));
        let moq = pricing.moq(w.variant_id);
        let alts = |need: i32| -> Vec<Alt> {
            let Some(v) = rv else { return vec![] };
            if !product.is_some_and(|p| p.3) {
                return vec![];
            }
            siblings
                .iter()
                .filter(|s| s.product_id == v.product_id && s.id != v.id && s.stock >= need.max(1))
                .take(6)
                .map(|s| Alt {
                    variant_id: s.id,
                    sku: s.sku.clone(),
                    options: s.options.clone(),
                    stock: s.stock,
                    unit: sib_pricing.variant(s).0,
                    moq: sib_pricing.moq(s.id),
                })
                .collect()
        };
        let was_m = was.get(&w.variant_id).map(|u| Money::new(*u, money::BASE));
        match p {
            None => lines.push(ReviewLine {
                variant_id: w.variant_id,
                product_id: rv.map(|v| v.product_id),
                product_slug: product.map(|p| p.1.clone()),
                title: product.map(|p| p.2.clone()).unwrap_or_else(|| "Discontinued Item".into()),
                sku: rv.map(|v| v.sku.clone()),
                options: rv.map(|v| v.options.clone()).unwrap_or(Value::Null),
                qty: w.qty,
                stock: 0,
                moq,
                unit: None,
                line: None,
                was: was_m,
                on_sale: false,
                status: "unavailable",
                message: Some("No longer available".into()),
                alternatives: alts(w.qty),
            }),
            Some((_, pl, view)) => {
                let stock = pl.variant.stock.max(0);
                let (status, message) = if stock == 0 {
                    ("out_of_stock", Some("Out of stock".to_string()))
                } else if w.qty > stock {
                    ("insufficient_stock", Some(format!("Only {stock} in stock")))
                } else if w.qty < moq {
                    ("below_moq", Some(format!("Minimum {moq} for this item")))
                } else {
                    ("ok", None)
                };
                let alternatives = if matches!(status, "out_of_stock" | "insufficient_stock") { alts(w.qty) } else { vec![] };
                lines.push(ReviewLine {
                    variant_id: w.variant_id,
                    product_id: Some(pl.variant.product_id),
                    product_slug: Some(view.product_slug.clone()),
                    title: pl.title.clone(),
                    sku: Some(pl.variant.sku.clone()),
                    options: pl.variant.options.clone(),
                    qty: w.qty,
                    stock,
                    moq,
                    unit: Some(view.unit.clone()),
                    line: Some(view.line.clone()),
                    was: was_m,
                    on_sale: pl.sale.is_some(),
                    status,
                    message,
                    alternatives,
                });
                if status == "ok" {
                    kept.push(cart::PricedLine {
                        variant: pl.variant.clone(),
                        title: pl.title.clone(),
                        qty: pl.qty,
                        aud_unit: pl.aud_unit,
                        unit: pl.unit,
                        sale: pl.sale.clone(),
                    });
                }
            }
        }
    }
    let subtotal: i64 = kept.iter().map(|l| l.unit * l.qty as i64).sum();
    let flat: Option<(Option<i64>,)> = sqlx::query_as("SELECT shipping_flat FROM orgs WHERE id = $1").bind(org).fetch_optional(db).await?;
    let ship = match flat.and_then(|f| f.0) {
        Some(f) => f,
        None => settings::shipping(db).await?.operator_flat,
    };
    let ship = if kept.is_empty() { 0 } else { ship };
    let ok = !lines.is_empty() && lines.iter().all(|l| l.status == "ok");
    let review = Review {
        currency: money::BASE,
        units: kept.iter().map(|l| l.qty as i64).sum(),
        subtotal: Money::new(subtotal, money::BASE),
        shipping: Money::new(ship, money::BASE),
        total: Money::new(subtotal + ship, money::BASE),
        lines,
        ok,
    };
    Ok((review, pricing, kept))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmIn {
    pub lines: Vec<Want>,
    pub payment_method_id: Option<Uuid>,
    #[serde(default)]
    pub pay_by_invoice: bool,
    pub po_number: Option<String>,
    pub idempotency_key: String,
    /// Where the lines came from (audit only).
    pub source: Option<Value>,
}

fn valid_key(k: &str) -> bool {
    (8..=80).contains(&k.len()) && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// POST /api/operator/reorder/confirm. `role` is the caller's org role (any member may buy, PLAN 52).
pub async fn confirm(st: &AppState, c: &Customer, org: Uuid, b: ConfirmIn) -> AppResult<Value> {
    crate::settings::ensure_open(&st.db).await?;
    let ctx = c.ctx();
    payment_methods::assert_not_agent(&ctx)?;
    if !valid_key(&b.idempotency_key) {
        return Err(AppError::bad("invalid_idempotency_key", "Missing or invalid idempotency key"));
    }
    if b.pay_by_invoice == b.payment_method_id.is_some() {
        return Err(AppError::bad("invalid_payment", "Choose a saved payment method or invoice"));
    }
    // Claim the key. A replay returns the stored outcome; a concurrent duplicate is told to wait.
    let claimed: Option<(String,)> = sqlx::query_as(
        "INSERT INTO reorder_attempts (customer_id, idempotency_key, org_id) VALUES ($1,$2,$3)
         ON CONFLICT DO NOTHING RETURNING status",
    )
    .bind(c.id)
    .bind(&b.idempotency_key)
    .bind(org)
    .fetch_optional(&st.db)
    .await?;
    if claimed.is_none() {
        let (status, response, at_org): (String, Option<Value>, Uuid) =
            sqlx::query_as("SELECT status, response, org_id FROM reorder_attempts WHERE customer_id = $1 AND idempotency_key = $2")
                .bind(c.id)
                .bind(&b.idempotency_key)
                .fetch_one(&st.db)
                .await?;
        if at_org != org {
            return Err(AppError::NotFound);
        }
        return match response {
            Some(mut r) => {
                r["replayed"] = json!(true);
                Ok(r)
            }
            None => Err(AppError::Conflict("in_progress", format!("This order is still being placed ({status})"))),
        };
    }
    match place(st, c, org, &b, &ctx).await {
        Ok(v) => Ok(v),
        Err(e) => {
            // Nothing was created: free the key so the same click can be retried after fixing the cause.
            sqlx::query("DELETE FROM reorder_attempts WHERE customer_id = $1 AND idempotency_key = $2 AND order_id IS NULL")
                .bind(c.id)
                .bind(&b.idempotency_key)
                .execute(&st.db)
                .await?;
            Err(e)
        }
    }
}

async fn save_attempt(st: &AppState, c: &Customer, key: &str, status: &str, order: Option<Uuid>, response: &Value) -> AppResult<()> {
    sqlx::query(
        "UPDATE reorder_attempts SET status = $3, order_id = COALESCE($4, order_id), response = $5 WHERE customer_id = $1 AND idempotency_key = $2",
    )
    .bind(c.id)
    .bind(key)
    .bind(status)
    .bind(order)
    .bind(response)
    .execute(&st.db)
    .await?;
    Ok(())
}

async fn place(st: &AppState, c: &Customer, org: Uuid, b: &ConfirmIn, ctx: &AuditCtx) -> AppResult<Value> {
    let wants = normalize(&b.lines)?;
    if wants.is_empty() {
        return Err(AppError::unprocessable("cart_empty", "Add at least one item"));
    }
    let (rev, pricing, kept) = review(&st.db, org, &wants, &HashMap::new()).await?;
    if let Some(bad) = rev.lines.iter().find(|l| l.status != "ok") {
        return Err(AppError::unprocessable(
            "reorder_invalid",
            format!("{} — {}. Review the order again.", bad.title, bad.message.as_deref().unwrap_or("unavailable")),
        ));
    }
    let (terms, org_name, status): (Option<i32>, String, String) =
        sqlx::query_as("SELECT invoice_terms, name, status FROM orgs WHERE id = $1").bind(org).fetch_one(&st.db).await?;
    if status != "approved" {
        return Err(AppError::Forbidden);
    }
    // Ownership + terms before anything touches Stripe (S9: another org's method id is a 404).
    let method = match b.payment_method_id {
        Some(id) => {
            let m = payment_methods::owned(&mut *st.db.acquire().await?, Owner::org(org), id, false).await?;
            if m.0.expired {
                return Err(AppError::unprocessable("method_expired", "That card has expired — choose another method"));
            }
            Some(m)
        }
        None => None,
    };
    if b.pay_by_invoice && terms.is_none() {
        return Err(AppError::unprocessable("invoice_not_enabled", "Invoice terms aren't enabled for your account"));
    }
    if st.cfg.stripe_secret.is_none() {
        return Err(AppError::unprocessable("payments_unavailable", "Payments aren't configured yet"));
    }
    let po: Option<String> = b.po_number.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(|p| p.chars().take(60).collect());

    let mut snap = NewOrder {
        customer_id: Some(c.id),
        org_id: Some(org),
        email: c.email.clone(),
        currency: money::BASE.into(),
        subtotal: rev.subtotal.amount,
        shipping: rev.shipping.amount,
        total: rev.total.amount,
        total_aud: rev.total.amount,
        net_aud: rev.subtotal.amount,
        shipping_method: Some("Operator Freight".into()),
        channel: "direct".into(),
        source: Some("reorder".into()),
        ip: c.client.ip.map(|i| i.to_string()),
        items: kept
            .iter()
            .map(|l| NewItem {
                variant_id: l.variant.id,
                sku: l.variant.sku.clone(),
                title: l.title.clone(),
                options: l.variant.options.clone(),
                qty: l.qty,
                unit: l.unit,
                line: l.unit * l.qty as i64,
                sale_id: l.sale.as_ref().map(|s| s.sale_id),
            })
            .collect(),
        ..Default::default()
    };
    let source = b.source.clone().unwrap_or(Value::Null);

    if b.pay_by_invoice {
        let terms = terms.unwrap_or_default();
        snap.status = "pending_invoice".into();
        let mut tx = st.db.begin().await?;
        let (oid, number) = orders::create(&mut tx, &snap, ctx).await?;
        audit::record(&mut tx, ctx, "reorder.confirm", "order", Some(oid.to_string()), None,
            Some(json!({"payment": "invoice", "source": source, "total": snap.total}))).await?;
        sqlx::query("UPDATE reorder_attempts SET order_id = $3, status = 'pending_invoice' WHERE customer_id = $1 AND idempotency_key = $2")
            .bind(c.id).bind(&b.idempotency_key).bind(oid).execute(&mut *tx).await?;
        tx.commit().await?;
        st.invalidate();
        let priced = priced_cart(&rev, pricing, kept, org);
        let stripe_customer = payment_methods::ensure_stripe_customer(st, Owner::org(org)).await;
        let sent = match stripe_customer {
            Ok(sc) => crate::routes::checkout::send_invoice(st, oid, number, org, &c.email, &org_name, Some(sc), terms, snap.shipping, &priced, po.as_deref()).await,
            Err(e) => Err(e),
        };
        let (inv_id, url) = match sent {
            Ok(v) => v,
            Err(e) => {
                if let Err(fe) = crate::routes::checkout::fail_invoice_order(st, oid, number, &e.to_string(), ctx).await {
                    tracing::error!(error = %fe, order = number, "could not mark failed reorder invoice");
                }
                let out = json!({"status": "failed", "order_number": number, "message": e.to_string()});
                save_attempt(st, c, &b.idempotency_key, "failed", Some(oid), &out).await?;
                return Err(e);
            }
        };
        let mut tx = st.db.begin().await?;
        let moved = sqlx::query("UPDATE orders SET status = 'invoiced', stripe_session = $2 WHERE id = $1 AND status = 'pending_invoice'")
            .bind(oid)
            .bind(&inv_id)
            .execute(&mut *tx)
            .await?;
        if moved.rows_affected() == 1 {
            let cogs = cogs(&mut tx, oid).await?;
            orders::book_sale(&mut tx, oid, number, "invoiced", money::BASE, snap.total, snap.total_aud, cogs).await?;
            orders::event(&mut tx, oid, "invoiced", json!({"invoice": inv_id}), ctx).await?;
            audit::record(&mut tx, ctx, "order.invoiced", "order", Some(oid.to_string()), Some(json!({"status": "pending_invoice"})),
                Some(json!({"status": "invoiced", "invoice": inv_id}))).await?;
        }
        tx.commit().await?;
        snap.status = "invoiced".into();
        orders::send_confirmation(st, &snap, number).await;
        let out = json!({"status": "invoiced", "order_id": oid, "order_number": number, "invoice_url": url});
        save_attempt(st, c, &b.idempotency_key, "invoiced", Some(oid), &out).await?;
        return Ok(out);
    }

    // Saved method (checked above: this org's, not expired).
    let (method, stripe_pm, stripe_customer) = method.ok_or_else(|| AppError::bad("invalid_payment", "Choose a payment method"))?;
    let method_id = method.id;
    snap.status = "pending".into();
    let mut tx = st.db.begin().await?;
    let (oid, number) = orders::create(&mut tx, &snap, ctx).await?;
    audit::record(&mut tx, ctx, "payment_method.use", "org", Some(org.to_string()), None,
        Some(json!({"payment_method_id": method_id, "label": payment_methods::label(&method), "order_id": oid, "order_number": number, "amount": snap.total}))).await?;
    audit::record(&mut tx, ctx, "reorder.confirm", "order", Some(oid.to_string()), None,
        Some(json!({"payment": "saved_method", "source": source, "total": snap.total}))).await?;
    sqlx::query("UPDATE reorder_attempts SET order_id = $3, status = 'pending' WHERE customer_id = $1 AND idempotency_key = $2")
        .bind(c.id).bind(&b.idempotency_key).bind(oid).execute(&mut *tx).await?;
    tx.commit().await?;
    st.invalidate();

    let mut f: Form = vec![];
    kv(&mut f, "amount", snap.total);
    kv(&mut f, "currency", "aud");
    kv(&mut f, "customer", &stripe_customer);
    kv(&mut f, "payment_method", &stripe_pm);
    kv(&mut f, "payment_method_types[0]", &method.kind);
    kv(&mut f, "confirm", "true");
    if method.kind == "au_becs_debit" {
        // Debited under the org's mandate (accepted when the account was added).
        kv(&mut f, "off_session", "true");
    } else {
        // On-session: the buyer is here; 3DS (if asked) runs in their browser via handleNextAction.
        kv(&mut f, "use_stripe_sdk", "true");
        kv(&mut f, "return_url", format!("{}/account/operator/reorder?placed={oid}", st.cfg.site_url));
    }
    kv(&mut f, "description", format!("Southstar order #{number}"));
    kv(&mut f, "metadata[reorder_order]", oid);
    kv(&mut f, "metadata[order_number]", number);
    kv(&mut f, "metadata[org_id]", org);
    if let Some(po) = &po {
        kv(&mut f, "metadata[po_number]", po);
    }
    let pi = match stripe::post(st, "/payment_intents", &f, Some(&format!("reorder-{oid}-pi"))).await {
        Ok(pi) => pi,
        Err(e) => {
            fail(st, oid, &e.to_string()).await?;
            let out = json!({"status": "failed", "order_number": number, "message": e.to_string()});
            save_attempt(st, c, &b.idempotency_key, "failed", Some(oid), &out).await?;
            return Err(e);
        }
    };
    if let Some(pid) = pi["id"].as_str() {
        sqlx::query("UPDATE orders SET stripe_payment_intent = $2 WHERE id = $1 AND stripe_payment_intent IS NULL").bind(oid).bind(pid).execute(&st.db).await?;
    }
    let out = settle(st, oid, number, &pi).await?;
    save_attempt(st, c, &b.idempotency_key, out["status"].as_str().unwrap_or("pending"), Some(oid), &out).await?;
    Ok(out)
}

/// Map a PaymentIntent's state onto the order. Shared by confirm, `/complete`, webhooks and the expiry job.
pub async fn settle(st: &AppState, oid: Uuid, number: i64, pi: &Value) -> AppResult<Value> {
    let base = |status: &str| json!({"status": status, "order_id": oid, "order_number": number});
    Ok(match pi["status"].as_str().unwrap_or_default() {
        "succeeded" => {
            finalize(st, oid, pi["id"].as_str()).await?;
            base("succeeded")
        }
        "processing" => base("processing"),
        "requires_action" => {
            let mut v = base("requires_action");
            v["client_secret"] = pi["client_secret"].clone();
            v
        }
        "requires_payment_method" | "canceled" => {
            let err = &pi["last_payment_error"];
            let msg = err["message"].as_str().unwrap_or("Payment was declined").to_string();
            fail(st, oid, &msg).await?;
            // A failed direct debit means the mandate needs attention (High To-Do).
            if err.is_object() && (pi["payment_method_types"][0] == "au_becs_debit" || err["payment_method"]["type"] == "au_becs_debit") {
                if let Some(pm) = err["payment_method"]["id"].as_str().or_else(|| pi["payment_method"].as_str()) {
                    payment_methods::mandate_failed(&st.db, pm, &msg).await?;
                }
            }
            let mut v = base("failed");
            v["message"] = json!(msg);
            v
        }
        // requires_confirmation / requires_capture: leave pending; the expiry job resolves it.
        _ => base("pending"),
    })
}

async fn cogs(conn: &mut sqlx::PgConnection, oid: Uuid) -> AppResult<i64> {
    let (cogs,): (i64,) =
        sqlx::query_as("SELECT COALESCE(sum(qty::bigint * COALESCE(unit_cost_aud, 0)), 0)::bigint FROM order_items WHERE order_id = $1")
            .bind(oid)
            .fetch_one(conn)
            .await?;
    Ok(cogs)
}

/// `pending` → `paid`, revenue booked (same ledger lines as every order). Idempotent.
pub async fn finalize(st: &AppState, oid: Uuid, pi: Option<&str>) -> AppResult<()> {
    let mut tx = st.db.begin().await?;
    let row: Option<(i64, String, String, i64, i64)> = sqlx::query_as(
        "UPDATE orders SET status = 'paid', stripe_payment_intent = COALESCE(stripe_payment_intent, $2)
         WHERE id = $1 AND status = 'pending' RETURNING number, email, currency, total, total_aud",
    )
    .bind(oid)
    .bind(pi)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((number, email, currency, total, total_aud)) = row else { return Ok(()) };
    let cogs = cogs(&mut tx, oid).await?;
    orders::book_sale(&mut tx, oid, number, "paid", &currency, total, total_aud, cogs).await?;
    orders::event(&mut tx, oid, "paid", json!({"payment_intent": pi}), &AuditCtx::system()).await?;
    audit::record(&mut tx, &AuditCtx::system(), "order.paid", "order", Some(oid.to_string()), Some(json!({"status": "pending"})),
        Some(json!({"status": "paid", "payment_intent": pi}))).await?;
    let out = json!({"status": "succeeded", "order_id": oid, "order_number": number});
    sqlx::query("UPDATE reorder_attempts SET status = 'succeeded', response = $2 WHERE order_id = $1").bind(oid).bind(&out).execute(&mut *tx).await?;
    tx.commit().await?;
    let items: Vec<(String, i32, i64)> = sqlx::query_as("SELECT title, qty, line FROM order_items WHERE order_id = $1 ORDER BY id")
        .bind(oid)
        .fetch_all(&st.db)
        .await?;
    let o = NewOrder {
        email,
        currency,
        total,
        items: items
            .into_iter()
            .map(|(title, qty, line)| NewItem { variant_id: Uuid::nil(), sku: String::new(), title, options: Value::Null, qty, unit: 0, line, sale_id: None })
            .collect(),
        ..Default::default()
    };
    orders::send_confirmation(st, &o, number).await;
    Ok(())
}

/// Payment failed / abandoned: `pending` → `failed`, reserved stock goes back. Nothing was booked.
pub async fn fail(st: &AppState, oid: Uuid, reason: &str) -> AppResult<()> {
    let mut tx = st.db.begin().await?;
    let row: Option<(i64,)> = sqlx::query_as("UPDATE orders SET status = 'failed' WHERE id = $1 AND status = 'pending' RETURNING number")
        .bind(oid)
        .fetch_optional(&mut *tx)
        .await?;
    let Some((number,)) = row else { return Ok(()) };
    let items: Vec<(Uuid, i32, i64)> = sqlx::query_as(
        "SELECT variant_id, qty, COALESCE(unit_cost_aud, 0) FROM order_items WHERE order_id = $1 AND variant_id IS NOT NULL ORDER BY variant_id",
    )
    .bind(oid)
    .fetch_all(&mut *tx)
    .await?;
    for (vid, qty, cost) in &items {
        crate::stock::apply(&mut tx, crate::stock::Move {
            variant_id: *vid, qty: *qty, reason: "cancel", ref_type: Some("order"), ref_id: Some(number.to_string()),
            unit_cost_aud: Some(*cost), note: Some("reorder payment failed"), actor: "system",
        }).await?;
    }
    let reason: String = reason.chars().take(300).collect();
    orders::event(&mut tx, oid, "payment_failed", json!({"error": reason}), &AuditCtx::system()).await?;
    audit::record(&mut tx, &AuditCtx::system(), "order.payment_failed", "order", Some(oid.to_string()),
        Some(json!({"status": "pending"})), Some(json!({"status": "failed", "error": reason}))).await?;
    let out = json!({"status": "failed", "order_id": oid, "order_number": number, "message": reason});
    sqlx::query("UPDATE reorder_attempts SET status = 'failed', response = $2 WHERE order_id = $1").bind(oid).bind(&out).execute(&mut *tx).await?;
    tx.commit().await?;
    st.invalidate();
    Ok(())
}

/// After `handleNextAction` (3DS) the client asks us to re-check. Org-scoped (S9).
pub async fn complete(st: &AppState, org: Uuid, oid: Uuid) -> AppResult<Value> {
    let row: Option<(i64, String, Option<String>)> =
        sqlx::query_as("SELECT number, status, stripe_payment_intent FROM orders WHERE id = $1 AND org_id = $2")
            .bind(oid)
            .bind(org)
            .fetch_optional(&st.db)
            .await?;
    let (number, status, pi) = row.ok_or(AppError::NotFound)?;
    match (status.as_str(), pi) {
        ("pending", Some(pi)) => {
            let pi = stripe::get(st, &format!("/payment_intents/{}", payment_methods::safe_id(&pi)?)).await?;
            settle(st, oid, number, &pi).await
        }
        ("paid" | "shipped" | "delivered", _) => Ok(json!({"status": "succeeded", "order_id": oid, "order_number": number})),
        ("invoiced", _) => Ok(json!({"status": "invoiced", "order_id": oid, "order_number": number})),
        _ => Ok(json!({"status": "failed", "order_id": oid, "order_number": number})),
    }
}

/// PaymentIntent webhooks for reorders (`metadata[reorder_order]`).
pub fn handles(kind: &str, obj: &Value) -> bool {
    kind.starts_with("payment_intent.") && obj["metadata"]["reorder_order"].is_string()
}

pub async fn webhook(st: &AppState, obj: &Value) -> AppResult<()> {
    let Some(oid) = obj["metadata"]["reorder_order"].as_str().and_then(|s| s.parse::<Uuid>().ok()) else { return Ok(()) };
    let row: Option<(i64, Option<String>)> = sqlx::query_as("SELECT number, stripe_payment_intent FROM orders WHERE id = $1").bind(oid).fetch_optional(&st.db).await?;
    let Some((number, known)) = row else { return Ok(()) };
    // Only the PaymentIntent we created for this order may settle it.
    if known.as_deref().is_some_and(|k| Some(k) != obj["id"].as_str()) {
        tracing::warn!(order = number, "reorder webhook for a different payment intent ignored");
        return Ok(());
    }
    settle(st, oid, number, obj).await?;
    Ok(())
}

/// Job: card reorders left in 3DS for over an hour are cancelled and their stock released.
/// BECS debits stay `processing` for days and are left alone.
pub async fn expire_stale(st: &AppState) -> AppResult<()> {
    if st.cfg.stripe_secret.is_none() {
        return Ok(());
    }
    let rows: Vec<(Uuid, i64, String)> = sqlx::query_as(
        "SELECT o.id, o.number, o.stripe_payment_intent FROM orders o
         WHERE o.status = 'pending' AND o.stripe_payment_intent IS NOT NULL AND o.created_at < now() - interval '1 hour'
           AND EXISTS (SELECT 1 FROM reorder_attempts r WHERE r.order_id = o.id)
         ORDER BY o.created_at LIMIT 20",
    )
    .fetch_all(&st.db)
    .await?;
    for (oid, number, pi) in rows {
        let Ok(id) = payment_methods::safe_id(&pi) else { continue };
        let cur = stripe::get(st, &format!("/payment_intents/{id}")).await?;
        match cur["status"].as_str().unwrap_or_default() {
            "succeeded" | "processing" | "canceled" => {
                settle(st, oid, number, &cur).await?;
            }
            _ => {
                let c = stripe::post(st, &format!("/payment_intents/{id}/cancel"), &vec![], Some(&format!("reorder-{oid}-cancel"))).await?;
                settle(st, oid, number, &c).await?;
            }
        }
    }
    Ok(())
}

fn priced_cart(rev: &Review, pricing: Pricing, lines: Vec<cart::PricedLine>, org: Uuid) -> PricedCart {
    PricedCart {
        view: CartView {
            id: Uuid::nil(),
            items: vec![],
            subtotal: rev.subtotal.clone(),
            discount: None,
            code: None,
            shipping_note: "Operator shipping rates apply".into(),
            total: rev.subtotal.clone(),
        },
        subtotal_aud: rev.subtotal.amount,
        lines,
        discount: None,
        pricing,
        org_id: Some(org),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_lines() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let out = normalize(&[Want { variant_id: a, qty: 2 }, Want { variant_id: b, qty: 0 }, Want { variant_id: a, qty: 3 }]).unwrap();
        assert_eq!(out, vec![Want { variant_id: a, qty: 5 }]);
        assert!(normalize(&[Want { variant_id: a, qty: -1 }]).is_err());
        assert!(normalize(&[Want { variant_id: a, qty: MAX_QTY + 1 }]).is_err());
    }

    #[test]
    fn idempotency_keys() {
        assert!(valid_key("3f2a9c1e-8b7d-4e6f-9a0b-1c2d3e4f5a6b"));
        assert!(!valid_key("short"));
        assert!(!valid_key("has space in it ok"));
    }
}
