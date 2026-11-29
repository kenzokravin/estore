//! Stripe Embedded Checkout + operator invoice checkout.

use axum::{
    extract::{Query, State},
    routing::{get, post},
    Json, Router,
};
use axum_extra::extract::CookieJar;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    audit::{self, AuditCtx},
    auth::{ClientInfo, MaybeCustomer, FIRST_VISIT_COOKIE, REF_COOKIE, VISIT_COOKIE},
    cart::{self, PricedCart},
    error::{AppError, AppResult},
    ledger,
    money,
    orders::{self, NewItem, NewOrder},
    routes::cart::ensure_cart,
    settings,
    state::AppState,
    stripe::{self, kv, Form},
};

pub fn router() -> Router<AppState> {
    Router::new().route("/checkout", post(create)).route("/checkout/status", get(status))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    currency: Option<String>,
    #[serde(default)]
    pay_by_invoice: bool,
    po_number: Option<String>,
}

fn cookie_uuid(jar: &CookieJar, name: &str) -> Option<Uuid> {
    jar.get(name).and_then(|c| c.value().parse().ok())
}

/// Visit attribution (channel/source) for the last visit cookie.
async fn attribution(st: &AppState, jar: &CookieJar) -> AppResult<(String, Option<String>, Option<Uuid>, Option<Uuid>)> {
    let last = cookie_uuid(jar, VISIT_COOKIE);
    let first = cookie_uuid(jar, FIRST_VISIT_COOKIE).or(last);
    let row: Option<(String, Option<String>)> = match last {
        Some(id) => sqlx::query_as("SELECT channel, source FROM visits WHERE id = $1").bind(id).fetch_optional(&st.db).await?,
        None => None,
    };
    let (channel, source) = row.unwrap_or(("direct".into(), None));
    Ok((channel, source, first, last))
}

/// Affiliate for the order: an affiliate code typed at checkout wins; else the ?ref cookie.
async fn affiliate_for(st: &AppState, priced: &PricedCart, jar: &CookieJar) -> AppResult<Option<Uuid>> {
    if let Some((d, _)) = &priced.discount {
        if d.affiliate_id.is_some() {
            return Ok(d.affiliate_id);
        }
    }
    let Some(code) = jar.get(REF_COOKIE).map(|c| c.value().to_ascii_uppercase()) else { return Ok(None) };
    let row: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM affiliates WHERE code = $1 AND status = 'approved'")
        .bind(code)
        .fetch_optional(&st.db)
        .await?;
    Ok(row.map(|r| r.0))
}

fn snapshot(priced: &PricedCart, currency: &str) -> NewOrder {
    let disc = priced.discount.as_ref().map(|(_, a)| a.amount).unwrap_or(0);
    NewOrder {
        currency: currency.to_string(),
        subtotal: priced.view.subtotal.amount,
        discount: disc,
        discount_id: priced.discount.as_ref().map(|(d, _)| d.id),
        discount_code: priced.discount.as_ref().map(|(d, _)| d.code.clone()),
        org_id: priced.org_id,
        items: priced
            .lines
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
    }
}

async fn create(
    State(st): State<AppState>,
    client: ClientInfo,
    MaybeCustomer(c): MaybeCustomer,
    jar: CookieJar,
    Json(b): Json<Body>,
) -> AppResult<(CookieJar, Json<Value>)> {
    st.limits.checkout.ip(client.ip)?;
    crate::settings::ensure_open(&st.db).await?;
    let currency = money::normalize(b.currency.as_deref());
    let (cart_id, jar) = ensure_cart(&st, jar, c.as_ref().map(|c| c.id)).await?;
    let priced = cart::price_cart(&st.db, cart_id, &currency, c.as_ref()).await?;
    if priced.lines.is_empty() {
        return Err(AppError::unprocessable("cart_empty", "Your bag is empty"));
    }
    for l in &priced.lines {
        if l.qty > l.variant.stock {
            return Err(AppError::unprocessable(
                "insufficient_stock",
                format!("{} — only {} left", l.title, l.variant.stock.max(0)),
            ));
        }
        let moq = priced.pricing.moq(l.variant.id);
        if l.qty < moq {
            return Err(AppError::unprocessable("below_moq", format!("{} has a minimum of {moq}", l.title)));
        }
    }
    // Stripe's per-currency minimum charge (PLAN 50).
    if let Err(m) = money::stripe_amount(priced.view.total.amount, &currency) {
        return Err(AppError::unprocessable("below_minimum", m));
    }

    let (channel, source, first_visit, last_visit) = attribution(&st, &jar).await?;
    let affiliate = affiliate_for(&st, &priced, &jar).await?;
    let mut snap = snapshot(&priced, &currency);
    snap.customer_id = c.as_ref().map(|c| c.id);
    snap.email = c.as_ref().map(|c| c.email.clone()).unwrap_or_default();
    snap.channel = channel;
    snap.source = source;
    snap.first_visit_id = first_visit;
    snap.last_visit_id = last_visit;
    snap.affiliate_id = affiliate;
    snap.ip = client.ip.map(|i| i.to_string());

    if b.pay_by_invoice {
        let cust = c.as_ref().ok_or(AppError::Unauthorized)?;
        let out = invoice_checkout(&st, cust, &priced, snap, b.po_number).await?;
        return Ok((jar, Json(out)));
    }

    let ship = settings::shipping(&st.db).await?;
    let free = priced.subtotal_aud >= ship.free_threshold || priced.discount.as_ref().is_some_and(|(_, a)| a.free_shipping);
    let fx = &priced.pricing.fx;
    let cur_l = currency.to_ascii_lowercase();

    let mut f: Form = vec![];
    kv(&mut f, "ui_mode", "embedded");
    kv(&mut f, "mode", "payment");
    kv(&mut f, "return_url", format!("{}/checkout/complete?session_id={{CHECKOUT_SESSION_ID}}", st.cfg.site_url));
    kv(&mut f, "automatic_tax[enabled]", "true");
    kv(&mut f, "shipping_address_collection[allowed_countries][0]", "AU");
    kv(&mut f, "phone_number_collection[enabled]", "true");
    kv(&mut f, "billing_address_collection", "auto");
    match &c {
        // PLAN 51: signed-in retail → their Stripe Customer, saved methods + opt-in "Save for next time".
        Some(cust) if priced.org_id.is_none() => crate::payment_methods::checkout_fields(&st, cust, &mut f).await?,
        Some(cust) => kv(&mut f, "customer_email", &cust.email),
        // Guests: Link stays enabled (automatic payment methods).
        None => kv(&mut f, "customer_creation", "always"),
    }
    for (i, l) in priced.lines.iter().enumerate() {
        let p = format!("line_items[{i}]");
        kv(&mut f, format!("{p}[quantity]"), l.qty);
        kv(&mut f, format!("{p}[price_data][currency]"), &cur_l);
        kv(&mut f, format!("{p}[price_data][unit_amount]"), l.unit);
        kv(&mut f, format!("{p}[price_data][tax_behavior]"), "inclusive");
        let opts = l.variant.options.as_object().map(|o| {
            o.values().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" / ")
        });
        kv(&mut f, format!("{p}[price_data][product_data][name]"), &l.title);
        if let Some(o) = opts.filter(|o| !o.is_empty()) {
            kv(&mut f, format!("{p}[price_data][product_data][description]"), o);
        }
        kv(&mut f, format!("{p}[price_data][product_data][metadata][variant_id]"), l.variant.id);
        kv(&mut f, format!("{p}[price_data][product_data][metadata][sku]"), &l.variant.sku);
    }
    let mut rates: Vec<(&str, i64, u32, u32)> = vec![];
    if priced.org_id.is_some() {
        let flat: Option<(Option<i64>,)> = sqlx::query_as("SELECT shipping_flat FROM orgs WHERE id = $1")
            .bind(priced.org_id)
            .fetch_optional(&st.db)
            .await?;
        let amt = flat.and_then(|f| f.0).unwrap_or(ship.operator_flat);
        rates.push(("Operator Freight", amt, 2, 7));
    } else {
        rates.push(("Standard (AusPost)", if free { 0 } else { ship.standard }, 2, 7));
        rates.push(("Express (AusPost)", ship.express, 1, 3));
    }
    for (i, (name, aud, min, max)) in rates.iter().enumerate() {
        let p = format!("shipping_options[{i}][shipping_rate_data]");
        kv(&mut f, format!("{p}[type]"), "fixed_amount");
        kv(&mut f, format!("{p}[display_name]"), name);
        kv(&mut f, format!("{p}[fixed_amount][amount]"), if *aud == 0 { 0 } else { fx.convert(*aud, &currency) });
        kv(&mut f, format!("{p}[fixed_amount][currency]"), &cur_l);
        kv(&mut f, format!("{p}[tax_behavior]"), "inclusive");
        kv(&mut f, format!("{p}[delivery_estimate][minimum][unit]"), "business_day");
        kv(&mut f, format!("{p}[delivery_estimate][minimum][value]"), min);
        kv(&mut f, format!("{p}[delivery_estimate][maximum][unit]"), "business_day");
        kv(&mut f, format!("{p}[delivery_estimate][maximum][value]"), max);
    }
    // One code per order: our engine computed the amount; mirror it as a single-use Stripe coupon.
    if let Some((d, a)) = &priced.discount {
        if a.amount > 0 {
            let mut cf: Form = vec![];
            kv(&mut cf, "amount_off", a.amount);
            kv(&mut cf, "currency", &cur_l);
            kv(&mut cf, "duration", "once");
            kv(&mut cf, "max_redemptions", 1);
            kv(&mut cf, "name", &d.code);
            let coupon = stripe::post(&st, "/coupons", &cf, None).await?;
            kv(&mut f, "discounts[0][coupon]", coupon["id"].as_str().unwrap_or_default());
        }
    }
    kv(&mut f, "metadata[cart_id]", cart_id);
    kv(&mut f, "metadata[channel]", &snap.channel);
    if let Some(cust) = &c {
        kv(&mut f, "metadata[customer_id]", cust.id);
    }

    let session = stripe::post(&st, "/checkout/sessions", &f, None).await?;
    let sid = session["id"].as_str().ok_or_else(|| anyhow::anyhow!("stripe: no session id"))?;
    sqlx::query("INSERT INTO checkouts (stripe_session, cart_id, snapshot) VALUES ($1,$2,$3)")
        .bind(sid)
        .bind(cart_id)
        .bind(serde_json::to_value(&snap).map_err(anyhow::Error::from)?)
        .execute(&st.db)
        .await?;
    Ok((jar, Json(json!({ "client_secret": session["client_secret"] }))))
}

/// Operators with Net terms. Crash/failure safe ordering:
/// 1. the order row is committed first as `pending_invoice` (stock reserved, no revenue booked);
/// 2. Stripe calls carry idempotency keys derived from the order id (`inv-<order>-…`), so a retry can't
///    create a second invoice, and the invoice carries `metadata[order_id]`;
/// 3. success → `invoiced` + receivable booked in one tx; a Stripe error → `failed` (stock released).
///
/// Anything left `pending_invoice` (process died mid-way) shows up in finance reconciliation as
/// `invoice_stuck`.
async fn invoice_checkout(
    st: &AppState,
    cust: &crate::auth::Customer,
    priced: &PricedCart,
    mut snap: NewOrder,
    po: Option<String>,
) -> AppResult<Value> {
    let org = priced.org_id.ok_or(AppError::Forbidden)?;
    let (terms, stripe_customer, name, flat): (Option<i32>, Option<String>, String, Option<i64>) =
        sqlx::query_as("SELECT invoice_terms, stripe_customer, name, shipping_flat FROM orgs WHERE id = $1")
            .bind(org)
            .fetch_one(&st.db)
            .await?;
    let terms = terms.ok_or_else(|| AppError::unprocessable("invoice_not_enabled", "Invoice terms aren't enabled for your account"))?;
    if snap.currency != money::BASE {
        return Err(AppError::unprocessable("invoice_currency", "Invoices are issued in AUD"));
    }
    if st.cfg.stripe_secret.is_none() {
        return Err(AppError::unprocessable("payments_unavailable", "Payments aren't configured yet"));
    }
    let ship = flat.unwrap_or(settings::shipping(&st.db).await?.operator_flat);
    snap.status = "pending_invoice".into();
    snap.email = cust.email.clone();
    snap.shipping = ship;
    snap.total = snap.subtotal + ship;
    snap.total_aud = snap.total;
    snap.net_aud = snap.subtotal;
    snap.stripe_session = None;
    snap.shipping_method = Some("Operator Freight".into());
    let ctx = cust.ctx();
    let mut tx = st.db.begin().await?;
    let (oid, number) = orders::create(&mut tx, &snap, &ctx).await?;
    tx.commit().await?;
    st.invalidate(); // stock reserved

    let sent = send_invoice(st, oid, number, org, &cust.email, &name, stripe_customer, terms, ship, priced, po.as_deref()).await;
    let (inv_id, url) = match sent {
        Ok(v) => v,
        Err(e) => {
            if let Err(fe) = fail_invoice_order(st, oid, number, &e.to_string(), &ctx).await {
                tracing::error!(error = %fe, order = number, "could not mark failed invoice order");
            }
            return Err(e);
        }
    };
    let mut tx = st.db.begin().await?;
    let moved = sqlx::query("UPDATE orders SET status = 'invoiced', stripe_session = $2 WHERE id = $1 AND status = 'pending_invoice'")
        .bind(oid)
        .bind(&inv_id)
        .execute(&mut *tx)
        .await?;
    if moved.rows_affected() == 0 {
        return Err(AppError::Conflict("order_changed", "This order changed while the invoice was being issued".into()));
    }
    let (cogs,): (i64,) =
        sqlx::query_as("SELECT COALESCE(sum(qty::bigint * COALESCE(unit_cost_aud, 0)), 0)::bigint FROM order_items WHERE order_id = $1")
            .bind(oid)
            .fetch_one(&mut *tx)
            .await?;
    orders::book_sale(&mut tx, oid, number, "invoiced", money::BASE, snap.subtotal + ship, snap.total_aud, cogs).await?;
    orders::event(&mut tx, oid, "invoiced", json!({"invoice": inv_id}), &ctx).await?;
    audit::record(&mut tx, &ctx, "order.invoiced", "order", Some(oid.to_string()), Some(json!({"status": "pending_invoice"})),
        Some(json!({"status": "invoiced", "invoice": inv_id}))).await?;
    sqlx::query("DELETE FROM cart_items WHERE cart_id IN (SELECT id FROM carts WHERE customer_id = $1)")
        .bind(cust.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    snap.status = "invoiced".into();
    orders::send_confirmation(st, &snap, number).await;
    Ok(json!({ "order_number": number, "invoice_url": url }))
}

/// Stripe side of an invoice order. Every call is keyed on the order id: re-running after a timeout
/// returns the same objects instead of creating duplicates.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn send_invoice(
    st: &AppState,
    oid: Uuid,
    number: i64,
    org: Uuid,
    email: &str,
    name: &str,
    stripe_customer: Option<String>,
    terms: i32,
    ship: i64,
    priced: &PricedCart,
    po: Option<&str>,
) -> AppResult<(String, Value)> {
    let customer_id = match stripe_customer {
        Some(id) => id,
        None => {
            let mut f: Form = vec![];
            kv(&mut f, "name", name);
            kv(&mut f, "email", email);
            kv(&mut f, "metadata[org_id]", org);
            let c = stripe::post(st, "/customers", &f, Some(&format!("org-customer-{org}"))).await?;
            let id = c["id"].as_str().unwrap_or_default().to_string();
            sqlx::query("UPDATE orgs SET stripe_customer = $2 WHERE id = $1").bind(org).bind(&id).execute(&st.db).await?;
            id
        }
    };
    let key = |part: &str| format!("inv-{oid}-{part}");
    let mut f: Form = vec![];
    kv(&mut f, "customer", &customer_id);
    kv(&mut f, "collection_method", "send_invoice");
    kv(&mut f, "days_until_due", terms);
    kv(&mut f, "currency", "aud");
    kv(&mut f, "metadata[org_id]", org);
    kv(&mut f, "metadata[order_id]", oid);
    kv(&mut f, "metadata[order_number]", number);
    if let Some(po) = po {
        kv(&mut f, "custom_fields[0][name]", "PO Number");
        kv(&mut f, "custom_fields[0][value]", po);
    }
    let inv = stripe::post(st, "/invoices", &f, Some(&key("create"))).await?;
    let inv_id = inv["id"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| anyhow::anyhow!("stripe: no invoice id"))?.to_string();
    // Remember the invoice on the order straight away so a straggler can be matched to it.
    sqlx::query("UPDATE orders SET stripe_session = $2 WHERE id = $1 AND stripe_session IS NULL")
        .bind(oid)
        .bind(&inv_id)
        .execute(&st.db)
        .await?;
    for (i, l) in priced.lines.iter().enumerate() {
        let mut f: Form = vec![];
        kv(&mut f, "customer", &customer_id);
        kv(&mut f, "invoice", &inv_id);
        kv(&mut f, "currency", "aud");
        kv(&mut f, "amount", l.unit * l.qty as i64);
        kv(&mut f, "description", format!("{} × {} ({})", l.qty, l.title, l.variant.sku));
        stripe::post(st, "/invoiceitems", &f, Some(&key(&format!("item-{i}")))).await?;
    }
    if ship > 0 {
        let mut f: Form = vec![];
        kv(&mut f, "customer", &customer_id);
        kv(&mut f, "invoice", &inv_id);
        kv(&mut f, "currency", "aud");
        kv(&mut f, "amount", ship);
        kv(&mut f, "description", "Freight");
        stripe::post(st, "/invoiceitems", &f, Some(&key("freight"))).await?;
    }
    let fin = stripe::post(st, &format!("/invoices/{inv_id}/finalize"), &vec![], Some(&key("finalize"))).await?;
    stripe::post(st, &format!("/invoices/{inv_id}/send"), &vec![], Some(&key("send"))).await?;
    Ok((inv_id, fin["hosted_invoice_url"].clone()))
}

/// Stripe refused / errored: release the reserved stock and reverse any commission booked at create.
pub(crate) async fn fail_invoice_order(st: &AppState, oid: Uuid, number: i64, reason: &str, ctx: &AuditCtx) -> AppResult<()> {
    let mut tx = st.db.begin().await?;
    let moved = sqlx::query("UPDATE orders SET status = 'failed' WHERE id = $1 AND status = 'pending_invoice'")
        .bind(oid)
        .execute(&mut *tx)
        .await?;
    if moved.rows_affected() == 0 {
        return Ok(());
    }
    let items: Vec<(Uuid, i32, i64)> = sqlx::query_as(
        "SELECT variant_id, qty, COALESCE(unit_cost_aud, 0) FROM order_items WHERE order_id = $1 AND variant_id IS NOT NULL ORDER BY variant_id",
    )
    .bind(oid)
    .fetch_all(&mut *tx)
    .await?;
    for (vid, qty, cost) in &items {
        crate::stock::apply(&mut tx, crate::stock::Move {
            variant_id: *vid, qty: *qty, reason: "cancel", ref_type: Some("order"), ref_id: Some(number.to_string()),
            unit_cost_aud: Some(*cost), note: Some("invoice failed"), actor: "system",
        }).await?;
    }
    let lines: Vec<(String, i64)> = sqlx::query_as(
        "SELECT account, (sum(credit) - sum(debit))::bigint FROM ledger_entries
         WHERE source_type IN ('order','commission') AND source_id = $1 GROUP BY account",
    )
    .bind(oid.to_string())
    .fetch_all(&mut *tx)
    .await?;
    let refs: Vec<(&str, i64)> = lines.iter().map(|(a, v)| (a.as_str(), *v)).collect();
    ledger::post(&mut tx, "order_cancel", &oid.to_string(), None, &format!("Invoice failed #{number}"), &refs).await?;
    sqlx::query("UPDATE affiliate_commissions SET status = 'reversed' WHERE order_id = $1").bind(oid).execute(&mut *tx).await?;
    let reason: String = reason.chars().take(300).collect();
    orders::event(&mut tx, oid, "invoice_failed", json!({"error": reason}), ctx).await?;
    audit::record(&mut tx, &AuditCtx::system(), "order.invoice_failed", "order", Some(oid.to_string()),
        Some(json!({"status": "pending_invoice"})), Some(json!({"status": "failed", "error": reason}))).await?;
    tx.commit().await?;
    st.invalidate();
    Ok(())
}

#[derive(Deserialize)]
struct StatusQ {
    session_id: String,
}

async fn status(State(st): State<AppState>, Query(q): Query<StatusQ>) -> AppResult<Json<Value>> {
    // Interpolated into a Stripe API path: allow only Stripe's id charset (no `/`, `..`, `?`).
    if !q.session_id.starts_with("cs_") || q.session_id.len() > 255 || !q.session_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(AppError::NotFound);
    }
    let s = stripe::get(&st, &format!("/checkout/sessions/{}", q.session_id)).await?;
    // Webhook normally creates the order; if it hasn't landed yet, do it now (idempotent).
    if s["payment_status"] == "paid" {
        complete_session(&st, &s).await?;
    }
    let num: Option<(i64,)> = sqlx::query_as("SELECT number FROM orders WHERE stripe_session = $1")
        .bind(&q.session_id)
        .fetch_optional(&st.db)
        .await?;
    Ok(Json(json!({ "status": s["status"], "payment_status": s["payment_status"], "order_number": num.map(|n| n.0) })))
}

/// Turn a paid Checkout Session into an order. Safe to call repeatedly.
pub async fn complete_session(st: &AppState, s: &Value) -> AppResult<()> {
    let sid = s["id"].as_str().unwrap_or_default();
    let exists: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM orders WHERE stripe_session = $1")
        .bind(sid)
        .fetch_optional(&st.db)
        .await?;
    if exists.is_some() {
        return Ok(());
    }
    let row: Option<(Option<Uuid>, Value)> =
        sqlx::query_as("SELECT cart_id, snapshot FROM checkouts WHERE stripe_session = $1")
            .bind(sid)
            .fetch_optional(&st.db)
            .await?;
    let Some((cart_id, snap)) = row else {
        tracing::warn!(sid, "paid session without snapshot");
        return Ok(());
    };
    let mut o: NewOrder = serde_json::from_value(snap).map_err(anyhow::Error::from)?;
    let currency = o.currency.clone();
    let fx = money::Fx::load(&st.db).await?;
    o.status = "paid".into();
    o.email = s["customer_details"]["email"].as_str().map(str::to_string).unwrap_or(o.email);
    o.total = s["amount_total"].as_i64().unwrap_or(o.subtotal - o.discount);
    o.shipping = s["total_details"]["amount_shipping"].as_i64().unwrap_or(0);
    o.tax = s["total_details"]["amount_tax"].as_i64().unwrap_or(0);
    let our_discount = o.discount;
    o.discount = s["total_details"]["amount_discount"].as_i64().unwrap_or(o.discount);
    if o.discount != our_discount {
        o.flags.push(format!("discount_mismatch:expected={our_discount},got={}", o.discount));
    }
    o.total_aud = fx.to_aud(o.total, &currency);
    o.net_aud = fx.to_aud(o.subtotal - o.discount, &currency);
    // S1: Stripe's total must equal what we priced (items − our discount + shipping we offered).
    let expected = o.subtotal - our_discount + o.shipping;
    if o.total != expected {
        o.flags.push(format!("amount_mismatch:expected={expected},got={}", o.total));
    }
    o.stripe_session = Some(sid.to_string());
    o.stripe_payment_intent = s["payment_intent"].as_str().map(str::to_string);
    let addr = if s["collected_information"]["shipping_details"].is_object() {
        s["collected_information"]["shipping_details"].clone()
    } else {
        s["shipping_details"].clone()
    };
    o.shipping_address = (!addr.is_null()).then_some(addr);
    o.shipping_method = Some(if o.shipping == 0 { "Standard (free)".into() } else { "AusPost".into() });

    let mut tx = st.db.begin().await?;
    let number = match orders::create(&mut tx, &o, &AuditCtx::system()).await {
        Ok((_, n)) => n,
        // Webhook and status poll raced; the other one won.
        Err(AppError::Db(sqlx::Error::Database(e))) if e.code().as_deref() == Some("23505") => return Ok(()),
        Err(e) => return Err(e),
    };
    if let Some(cid) = cart_id {
        sqlx::query("DELETE FROM cart_items WHERE cart_id = $1").bind(cid).execute(&mut *tx).await?;
        sqlx::query("UPDATE carts SET discount_id = NULL WHERE id = $1").bind(cid).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    st.invalidate(); // stock changed
    orders::send_confirmation(st, &o, number).await;
    Ok(())
}
