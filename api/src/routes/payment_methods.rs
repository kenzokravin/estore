//! Saved payment methods, saved order lists, one-click reorder, Buy Again (PLAN 51–55).
//!
//! Mounted under `/api` only (never `/agent`). Every handler takes a human session (`Customer`) or an
//! `AdminUser`; data is scoped by owner (S9). See `crate::payment_methods` for the agent guard.

use axum::{
    extract::{Path, Query, State},
    routing::{delete, get, post, put},
    Json, Router,
};
use axum_extra::extract::CookieJar;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    audit,
    auth::{AdminUser, Customer},
    cart,
    error::{AppError, AppResult},
    money,
    payment_methods::{self as pm, Owner},
    reorder::{self, Want},
    routes::{account, cart::ensure_cart, public::CurrencyQ},
    state::AppState,
    stripe::{self, kv, Form},
};

pub fn router() -> Router<AppState> {
    Router::new()
        // retail
        .route("/account/payment-methods", get(account_list))
        .route("/account/payment-methods/{id}", delete(account_remove))
        .route("/account/payment-methods/{id}/default", post(account_default))
        .route("/account/orders/{id}/buy-again", post(buy_again))
        // operator org methods
        .route("/operator/payment-methods", get(org_list))
        .route("/operator/payment-methods/setup", post(org_setup))
        .route("/operator/payment-methods/sync", post(org_sync))
        .route("/operator/payment-methods/{id}", delete(org_remove))
        .route("/operator/payment-methods/{id}/default", post(org_default))
        // saved order lists
        .route("/operator/lists", get(lists).post(list_create))
        .route("/operator/lists/{id}", put(list_update).delete(list_delete))
        // reorder
        .route("/operator/reorder/review", post(review))
        .route("/operator/reorder/confirm", post(confirm))
        .route("/operator/reorder/{order_id}/complete", post(complete))
}

/// Mounted inside the admin router (hidden, no-store, unauthenticated → 404).
pub fn admin_router() -> Router<AppState> {
    Router::new()
        .route("/payment-methods", get(admin_list))
        .route("/payment-methods/{id}", delete(admin_remove))
}

/// Stripe's BECS Direct Debit Request service agreement (shown with the mandate text, PLAN 52).
pub const BECS_DDR_URL: &str = "https://stripe.com/au-becs-dd-service-agreement/legal";

fn becs_mandate_text(org_name: &str) -> String {
    format!(
        "By providing your bank account details, you agree to this Direct Debit Request and the Direct Debit Request service \
         agreement, and authorise Stripe Payments Australia Pty Ltd ACN 160 180 343 Direct Debit User ID number 507156 \
         (“Stripe”) to debit your account through the Bulk Electronic Clearing System (BECS) on behalf of Southstar \
         (the “Merchant”) for any amounts separately communicated to you by the Merchant. You certify that you are either an \
         account holder or an authorised signatory on the account listed above, for {org_name}."
    )
}

// ── retail ─────────────────────────────────────────────────────

async fn account_list(State(st): State<AppState>, c: Customer) -> AppResult<Json<Value>> {
    pm::assert_not_agent(&c.ctx())?;
    let items = pm::list(&st.db, Owner::retail(&c)).await?;
    Ok(Json(json!({ "items": items, "reauth_minutes": crate::auth::REAUTH_MINUTES })))
}

async fn account_default(State(st): State<AppState>, c: Customer, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    pm::set_default(&st, Owner::retail(&c), id, &c.ctx()).await?;
    Ok(Json(json!({ "ok": true })))
}

/// S21: removing a method needs a password / email-link proof from the last 15 minutes.
async fn account_remove(State(st): State<AppState>, c: Customer, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    c.require_recent_auth()?;
    pm::remove(&st, Owner::retail(&c), id, &c.ctx()).await?;
    Ok(Json(json!({ "ok": true })))
}

/// Retail "Buy Again": every line of a past order that is still on sale and in stock goes into the
/// cart (qty capped at stock and 99); the rest come back as `skipped` with a reason.
async fn buy_again(
    State(st): State<AppState>,
    c: Customer,
    jar: CookieJar,
    Path(order_id): Path<Uuid>,
    Query(q): Query<CurrencyQ>,
) -> AppResult<(CookieJar, Json<Value>)> {
    let verified = account::verified(&st, &c).await?;
    let lines: Vec<(Option<Uuid>, String, Value, i32, Option<i32>, Option<String>)> = sqlx::query_as(&format!(
        "SELECT oi.variant_id, oi.title, oi.options, oi.qty, v.stock, p.status FROM order_items oi JOIN orders o ON o.id = oi.order_id
         LEFT JOIN variants v ON v.id = oi.variant_id LEFT JOIN products p ON p.id = v.product_id
         WHERE o.id = $4 AND {} ORDER BY oi.id",
        account::owns_order(1, 2, 3)
    ))
    .bind(c.id)
    .bind(&c.email)
    .bind(verified)
    .bind(order_id)
    .fetch_all(&st.db)
    .await?;
    if lines.is_empty() {
        return Err(AppError::NotFound);
    }
    let (cart_id, jar) = ensure_cart(&st, jar, Some(c.id)).await?;
    let mut add_ids = vec![];
    let mut add_qty = vec![];
    let mut skipped = vec![];
    for (vid, title, options, qty, stock, status) in &lines {
        let reason = match (vid, stock, status.as_deref()) {
            (Some(_), Some(s), Some("active")) if *s > 0 => None,
            (Some(_), Some(_), Some("active")) => Some("Out of stock"),
            _ => Some("No longer available"),
        };
        match (reason, vid) {
            (None, Some(v)) => {
                add_ids.push(*v);
                add_qty.push((*qty).min(stock.unwrap_or(0)).clamp(1, 99));
            }
            (r, _) => skipped.push(json!({"title": title, "options": options, "qty": qty, "reason": r})),
        }
    }
    if !add_ids.is_empty() {
        sqlx::query(
            "INSERT INTO cart_items (cart_id, variant_id, qty)
             SELECT $1, w.variant_id, w.qty FROM unnest($2::uuid[], $3::int[]) AS w(variant_id, qty)
             ON CONFLICT (cart_id, variant_id) DO UPDATE SET qty = LEAST(cart_items.qty + EXCLUDED.qty, 99)",
        )
        .bind(cart_id)
        .bind(&add_ids)
        .bind(&add_qty)
        .execute(&st.db)
        .await?;
    }
    let currency = money::normalize(q.currency.as_deref());
    sqlx::query("UPDATE carts SET currency = $2 WHERE id = $1").bind(cart_id).bind(&currency).execute(&st.db).await?;
    let priced = cart::price_cart(&st.db, cart_id, &currency, Some(&c)).await?;
    Ok((jar, Json(json!({ "cart": priced.view, "added": add_ids.len(), "skipped": skipped }))))
}

// ── operator membership ────────────────────────────────────────

/// (org, role, org name, invoice terms) for an approved org the customer belongs to — else 403.
async fn membership(st: &AppState, c: &Customer) -> AppResult<(Uuid, String, String, Option<i32>)> {
    pm::assert_not_agent(&c.ctx())?;
    let row: Option<(Uuid, String, String, Option<i32>)> = sqlx::query_as(
        "SELECT m.org_id, m.role, o.name, o.invoice_terms FROM org_members m JOIN orgs o ON o.id = m.org_id
         WHERE m.customer_id = $1 AND o.status = 'approved'",
    )
    .bind(c.id)
    .fetch_optional(&st.db)
    .await?;
    row.ok_or(AppError::Forbidden)
}

/// PLAN 52: only `org_admin` adds/removes/sets default; buyers can use.
async fn org_admin(st: &AppState, c: &Customer) -> AppResult<(Uuid, String)> {
    let (org, role, name, _) = membership(st, c).await?;
    if role != "org_admin" {
        return Err(AppError::ForbiddenCode("org_admin_only", "Only an organisation admin can change payment methods".into()));
    }
    Ok((org, name))
}

async fn org_list(State(st): State<AppState>, c: Customer) -> AppResult<Json<Value>> {
    let (org, role, name, terms) = membership(&st, &c).await?;
    let items = pm::list(&st.db, Owner::org(org)).await?;
    Ok(Json(json!({
        "items": items,
        "can_manage": role == "org_admin",
        "invoice_terms": terms,
        "becs_mandate": { "text": becs_mandate_text(&name), "agreement_url": BECS_DDR_URL },
        "payments_configured": st.cfg.stripe_secret.is_some(),
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetupIn {
    #[serde(rename = "type")]
    kind: String,
}

/// Start adding a card or BECS bank account: SetupIntent on the org's Stripe Customer. The browser
/// confirms it with Stripe.js (card / BECS details go straight to Stripe), then calls `/sync`.
async fn org_setup(State(st): State<AppState>, c: Customer, Json(b): Json<SetupIn>) -> AppResult<Json<Value>> {
    st.limits.checkout.ip(c.client.ip)?;
    let (org, name) = org_admin(&st, &c).await?;
    if !matches!(b.kind.as_str(), "card" | "au_becs_debit") {
        return Err(AppError::bad("invalid_type", "Choose a card or an Australian bank account"));
    }
    let sc = pm::ensure_stripe_customer(&st, Owner::org(org)).await?;
    let mut f: Form = vec![];
    kv(&mut f, "customer", &sc);
    kv(&mut f, "payment_method_types[0]", &b.kind);
    // Cards are charged with the buyer present (3DS on-session); BECS debits run under the mandate.
    kv(&mut f, "usage", if b.kind == "card" { "on_session" } else { "off_session" });
    kv(&mut f, "metadata[org_id]", org);
    kv(&mut f, "metadata[added_by]", c.id);
    let si = stripe::post(&st, "/setup_intents", &f, None).await?;
    let mut out = json!({ "client_secret": si["client_secret"], "type": b.kind });
    if b.kind == "au_becs_debit" {
        out["becs_mandate"] = json!({ "text": becs_mandate_text(&name), "agreement_url": BECS_DDR_URL });
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SyncIn {
    setup_intent: String,
}

/// After Stripe.js confirmed the SetupIntent: verify it belongs to this org's Stripe Customer, then store
/// the method (the `setup_intent.succeeded` / `payment_method.attached` webhooks converge on the same row).
async fn org_sync(State(st): State<AppState>, c: Customer, Json(b): Json<SyncIn>) -> AppResult<Json<Value>> {
    let (org, _) = org_admin(&st, &c).await?;
    if !b.setup_intent.starts_with("seti_") {
        return Err(AppError::NotFound);
    }
    let si = stripe::get(&st, &format!("/setup_intents/{}?expand[]=payment_method", pm::safe_id(&b.setup_intent)?)).await?;
    let (sc,): (Option<String>,) = sqlx::query_as("SELECT stripe_customer FROM orgs WHERE id = $1").bind(org).fetch_one(&st.db).await?;
    if sc.is_none() || si["customer"].as_str() != sc.as_deref() {
        return Err(AppError::NotFound);
    }
    if !matches!(si["status"].as_str(), Some("succeeded" | "processing")) {
        return Err(AppError::unprocessable("setup_incomplete", "That payment method wasn't confirmed — try again"));
    }
    let id = pm::upsert(&st, &si["payment_method"], &c.ctx(), Some(c.id)).await?;
    Ok(Json(json!({ "ok": id.is_some(), "id": id, "items": pm::list(&st.db, Owner::org(org)).await? })))
}

async fn org_default(State(st): State<AppState>, c: Customer, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    let (org, _) = org_admin(&st, &c).await?;
    pm::set_default(&st, Owner::org(org), id, &c.ctx()).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn org_remove(State(st): State<AppState>, c: Customer, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    let (org, _) = org_admin(&st, &c).await?;
    c.require_recent_auth()?;
    pm::remove(&st, Owner::org(org), id, &c.ctx()).await?;
    Ok(Json(json!({ "ok": true })))
}

// ── saved order lists ──────────────────────────────────────────

async fn lists_json(st: &AppState, org: Uuid) -> AppResult<Vec<Value>> {
    let lists: Vec<(Uuid, String, Option<String>, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT l.id, l.name, c.email, l.updated_at FROM order_lists l LEFT JOIN customers c ON c.id = l.created_by
         WHERE l.org_id = $1 ORDER BY lower(l.name)",
    )
    .bind(org)
    .fetch_all(&st.db)
    .await?;
    let ids: Vec<Uuid> = lists.iter().map(|l| l.0).collect();
    let items: Vec<(Uuid, Uuid, i32, String, Value, String, String, bool, i32)> = sqlx::query_as(
        "SELECT i.list_id, i.variant_id, i.qty, v.sku, v.options, p.title, p.slug, p.status = 'active', v.stock
         FROM order_list_items i JOIN variants v ON v.id = i.variant_id JOIN products p ON p.id = v.product_id
         WHERE i.list_id = ANY($1) ORDER BY p.title, v.sku",
    )
    .bind(&ids)
    .fetch_all(&st.db)
    .await?;
    Ok(lists
        .into_iter()
        .map(|l| {
            let its: Vec<Value> = items
                .iter()
                .filter(|i| i.0 == l.0)
                .map(|i| json!({"variant_id": i.1, "qty": i.2, "sku": i.3, "options": i.4, "title": i.5, "product_slug": i.6, "active": i.7, "stock": i.8}))
                .collect();
            let units: i64 = its.iter().map(|i| i["qty"].as_i64().unwrap_or(0)).sum();
            json!({"id": l.0, "name": l.1, "created_by": l.2, "updated_at": l.3, "units": units, "items": its})
        })
        .collect())
}

async fn lists(State(st): State<AppState>, c: Customer) -> AppResult<Json<Value>> {
    let (org, ..) = membership(&st, &c).await?;
    Ok(Json(json!({ "items": lists_json(&st, org).await? })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListIn {
    name: Option<String>,
    items: Option<Vec<Want>>,
    /// Create from a past order of this org.
    from_order: Option<Uuid>,
}

fn clean_name(n: Option<&str>) -> AppResult<Option<String>> {
    match n.map(str::trim) {
        None => Ok(None),
        Some(n) if n.is_empty() || n.chars().count() > 120 => Err(AppError::bad("invalid_name", "Give the list a name (up to 120 characters)")),
        Some(n) => Ok(Some(n.to_string())),
    }
}

async fn write_items(tx: &mut sqlx::PgConnection, list: Uuid, items: &[Want]) -> AppResult<()> {
    sqlx::query("DELETE FROM order_list_items WHERE list_id = $1").bind(list).execute(&mut *tx).await?;
    let ids: Vec<Uuid> = items.iter().map(|w| w.variant_id).collect();
    let qty: Vec<i32> = items.iter().map(|w| w.qty).collect();
    // Unknown variant ids are dropped by the join (S1: ids only, nothing else from the client).
    sqlx::query(
        "INSERT INTO order_list_items (list_id, variant_id, qty)
         SELECT $1, v.id, w.qty FROM unnest($2::uuid[], $3::int[]) AS w(variant_id, qty) JOIN variants v ON v.id = w.variant_id",
    )
    .bind(list)
    .bind(&ids)
    .bind(&qty)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE order_lists SET updated_at = now() WHERE id = $1").bind(list).execute(&mut *tx).await?;
    Ok(())
}

async fn list_create(State(st): State<AppState>, c: Customer, Json(b): Json<ListIn>) -> AppResult<Json<Value>> {
    let (org, ..) = membership(&st, &c).await?;
    let name = clean_name(b.name.as_deref())?.ok_or_else(|| AppError::bad("invalid_name", "Give the list a name"))?;
    let items = match (b.from_order, &b.items) {
        (Some(o), _) => reorder::from_order(&st.db, org, o).await?.0,
        (None, Some(i)) => reorder::normalize(i)?,
        (None, None) => vec![],
    };
    if items.is_empty() {
        return Err(AppError::unprocessable("list_empty", "Add at least one item to the list"));
    }
    let mut tx = st.db.begin().await?;
    let (id,): (Uuid,) = sqlx::query_as("INSERT INTO order_lists (org_id, name, created_by) VALUES ($1,$2,$3) RETURNING id")
        .bind(org)
        .bind(&name)
        .bind(c.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
                AppError::Conflict("duplicate_name", "You already have a list with that name".into())
            }
            _ => e.into(),
        })?;
    write_items(&mut tx, id, &items).await?;
    audit::record(&mut tx, &c.ctx(), "order_list.create", "org", Some(org.to_string()), None,
        Some(json!({"list_id": id, "name": name, "lines": items.len(), "from_order": b.from_order}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "items": lists_json(&st, org).await? })))
}

async fn list_update(State(st): State<AppState>, c: Customer, Path(id): Path<Uuid>, Json(b): Json<ListIn>) -> AppResult<Json<Value>> {
    let (org, ..) = membership(&st, &c).await?;
    let name = clean_name(b.name.as_deref())?;
    let items = b.items.as_deref().map(reorder::normalize).transpose()?;
    if items.as_ref().is_some_and(Vec::is_empty) {
        return Err(AppError::unprocessable("list_empty", "A list needs at least one item — delete it instead"));
    }
    let mut tx = st.db.begin().await?;
    let before: Option<(String,)> = sqlx::query_as("SELECT name FROM order_lists WHERE id = $1 AND org_id = $2 FOR UPDATE")
        .bind(id)
        .bind(org)
        .fetch_optional(&mut *tx)
        .await?;
    let (old_name,) = before.ok_or(AppError::NotFound)?;
    if let Some(n) = &name {
        sqlx::query("UPDATE order_lists SET name = $2, updated_at = now() WHERE id = $1").bind(id).bind(n).execute(&mut *tx).await?;
    }
    if let Some(items) = &items {
        write_items(&mut tx, id, items).await?;
    }
    audit::record(&mut tx, &c.ctx(), "order_list.update", "org", Some(org.to_string()), Some(json!({"list_id": id, "name": old_name})),
        Some(json!({"list_id": id, "name": name, "lines": items.as_ref().map(Vec::len)}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "items": lists_json(&st, org).await? })))
}

async fn list_delete(State(st): State<AppState>, c: Customer, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    let (org, ..) = membership(&st, &c).await?;
    let mut tx = st.db.begin().await?;
    let gone: Option<(String,)> = sqlx::query_as("DELETE FROM order_lists WHERE id = $1 AND org_id = $2 RETURNING name")
        .bind(id)
        .bind(org)
        .fetch_optional(&mut *tx)
        .await?;
    let (name,) = gone.ok_or(AppError::NotFound)?;
    audit::record(&mut tx, &c.ctx(), "order_list.delete", "org", Some(org.to_string()), Some(json!({"list_id": id, "name": name})), None).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

// ── reorder ────────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewIn {
    order_id: Option<Uuid>,
    list_id: Option<Uuid>,
    /// Edited lines from the review screen (qty changes, swapped alternatives).
    lines: Option<Vec<Want>>,
}

async fn review(State(st): State<AppState>, c: Customer, Json(b): Json<ReviewIn>) -> AppResult<Json<Value>> {
    let (org, role, _, terms) = membership(&st, &c).await?;
    let (wants, was, source) = match (b.lines, b.order_id, b.list_id) {
        (Some(l), o, li) => {
            // Keep the "was" prices of the source order while the buyer edits.
            let was = match o {
                Some(o) => reorder::from_order(&st.db, org, o).await?.1,
                None => Default::default(),
            };
            (reorder::normalize(&l)?, was, json!({"order_id": o, "list_id": li}))
        }
        (None, Some(o), _) => {
            let (w, was) = reorder::from_order(&st.db, org, o).await?;
            let (number,): (i64,) = sqlx::query_as("SELECT number FROM orders WHERE id = $1").bind(o).fetch_one(&st.db).await?;
            (w, was, json!({"order_id": o, "order_number": number}))
        }
        (None, None, Some(l)) => {
            let w = reorder::from_list(&st.db, org, l).await?;
            let (name,): (String,) = sqlx::query_as("SELECT name FROM order_lists WHERE id = $1").bind(l).fetch_one(&st.db).await?;
            (w, Default::default(), json!({"list_id": l, "list_name": name}))
        }
        _ => return Err(AppError::bad("missing_source", "Pick a past order or a saved list")),
    };
    let (rev, _, _) = reorder::review(&st.db, org, &wants, &was).await?;
    let methods = pm::list(&st.db, Owner::org(org)).await?;
    Ok(Json(json!({
        "review": rev,
        "source": source,
        "payment": {
            "methods": methods.into_iter().filter(|m| !m.expired).collect::<Vec<_>>(),
            "invoice_terms": terms,
            "configured": st.cfg.stripe_secret.is_some(),
        },
        "role": role,
    })))
}

async fn confirm(State(st): State<AppState>, c: Customer, Json(b): Json<reorder::ConfirmIn>) -> AppResult<Json<Value>> {
    st.limits.checkout.ip(c.client.ip)?;
    let (org, ..) = membership(&st, &c).await?;
    Ok(Json(reorder::confirm(&st, &c, org, b).await?))
}

async fn complete(State(st): State<AppState>, c: Customer, Path(order_id): Path<Uuid>) -> AppResult<Json<Value>> {
    let (org, ..) = membership(&st, &c).await?;
    Ok(Json(reorder::complete(&st, org, order_id).await?))
}

// ── admin ──────────────────────────────────────────────────────

#[derive(Deserialize)]
struct AdminQ {
    org_id: Option<Uuid>,
    customer_id: Option<Uuid>,
}

/// Org detail / customer profile: brand, last4, expiry only.
async fn admin_list(State(st): State<AppState>, a: AdminUser, Query(q): Query<AdminQ>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let owner = match (q.org_id, q.customer_id) {
        (Some(o), None) => Owner::Org(o),
        (None, Some(c)) => Owner::Customer(c),
        _ => return Err(AppError::bad("invalid_owner", "Pass org_id or customer_id")),
    };
    Ok(Json(json!({ "items": pm::list(&st.db, owner).await?, "can_remove": a.is_super() })))
}

/// Superadmin removal (S21 step-up), detached in Stripe and audited.
async fn admin_remove(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    let row: Option<(Option<Uuid>, Option<Uuid>)> =
        sqlx::query_as("SELECT customer_id, org_id FROM payment_methods WHERE id = $1").bind(id).fetch_optional(&st.db).await?;
    let (c, o) = row.ok_or(AppError::NotFound)?;
    let owner = c.map(Owner::Customer).or(o.map(Owner::Org)).ok_or(AppError::NotFound)?;
    pm::remove(&st, owner, id, &a.ctx()).await?;
    Ok(Json(json!({ "ok": true })))
}
