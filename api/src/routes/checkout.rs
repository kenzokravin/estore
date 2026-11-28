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
    audit::AuditCtx,
    auth::{ClientInfo, MaybeCustomer, FIRST_VISIT_COOKIE, REF_COOKIE, VISIT_COOKIE},
    cart::{self, PricedCart},
    error::{AppError, AppResult},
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
    if let Some(cust) = &c {
        kv(&mut f, "customer_email", &cust.email);
    } else {
        kv(&mut f, "customer_creation", "always");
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

/// Operators with Net terms: create order now (status invoiced) and a Stripe invoice.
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
    let customer_id = match stripe_customer {
        Some(id) => id,
        None => {
            let mut f: Form = vec![];
            kv(&mut f, "name", &name);
            kv(&mut f, "email", &cust.email);
            kv(&mut f, "metadata[org_id]", org);
            let c = stripe::post(st, "/customers", &f, None).await?;
            let id = c["id"].as_str().unwrap_or_default().to_string();
            sqlx::query("UPDATE orgs SET stripe_customer = $2 WHERE id = $1").bind(org).bind(&id).execute(&st.db).await?;
            id
        }
    };
    let ship = flat.unwrap_or(settings::shipping(&st.db).await?.operator_flat);
    let mut f: Form = vec![];
    kv(&mut f, "customer", &customer_id);
    kv(&mut f, "collection_method", "send_invoice");
    kv(&mut f, "days_until_due", terms);
    kv(&mut f, "currency", "aud");
    kv(&mut f, "metadata[org_id]", org);
    if let Some(po) = &po {
        kv(&mut f, "custom_fields[0][name]", "PO Number");
        kv(&mut f, "custom_fields[0][value]", po);
    }
    let inv = stripe::post(st, "/invoices", &f, None).await?;
    let inv_id = inv["id"].as_str().unwrap_or_default().to_string();
    for l in &priced.lines {
        let mut f: Form = vec![];
        kv(&mut f, "customer", &customer_id);
        kv(&mut f, "invoice", &inv_id);
        kv(&mut f, "currency", "aud");
        kv(&mut f, "amount", l.unit * l.qty as i64);
        kv(&mut f, "description", format!("{} × {} ({})", l.qty, l.title, l.variant.sku));
        stripe::post(st, "/invoiceitems", &f, None).await?;
    }
    if ship > 0 {
        let mut f: Form = vec![];
        kv(&mut f, "customer", &customer_id);
        kv(&mut f, "invoice", &inv_id);
        kv(&mut f, "currency", "aud");
        kv(&mut f, "amount", ship);
        kv(&mut f, "description", "Freight");
        stripe::post(st, "/invoiceitems", &f, None).await?;
    }
    let fin = stripe::post(st, &format!("/invoices/{inv_id}/finalize"), &vec![], None).await?;
    stripe::post(st, &format!("/invoices/{inv_id}/send"), &vec![], None).await?;

    snap.status = "invoiced".into();
    snap.email = cust.email.clone();
    snap.shipping = ship;
    snap.total = snap.subtotal + ship;
    snap.total_aud = snap.total;
    snap.net_aud = snap.subtotal;
    snap.stripe_session = Some(inv_id.clone());
    snap.shipping_method = Some("Operator Freight".into());
    let mut tx = st.db.begin().await?;
    let (_, number) = orders::create(&mut tx, &snap, &cust.ctx()).await?;
    sqlx::query("DELETE FROM cart_items WHERE cart_id IN (SELECT id FROM carts WHERE customer_id = $1)")
        .bind(cust.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    orders::send_confirmation(st, &snap, number).await;
    Ok(json!({ "order_number": number, "invoice_url": fin["hosted_invoice_url"] }))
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
