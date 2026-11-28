//! Commercial operators (B2B orgs) and affiliates — customer-facing side.

use axum::{
    extract::{Path, State},
    routing::{delete, get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    audit,
    auth::{self, Customer},
    catalog::{self, Pricing},
    error::{AppError, AppResult},
    money::{self, Money},
    routes::{
        account::{orders_json, OrderRow, ORDER_COLS},
        subscribe::{is_bot, valid_email},
    },
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/operator/apply", post(operator_apply))
        .route("/operators/apply", post(operator_apply_public))
        .route("/operator/me", get(operator_me))
        .route("/operator/org", get(operator_org))
        .route("/operator/catalog", get(operator_catalog))
        .route("/operator/orders", get(operator_orders))
        .route("/operator/members", post(add_member))
        .route("/operator/members/{customer_id}", delete(remove_member))
        .route("/affiliate/apply", post(affiliate_apply))
        .route("/affiliates/apply", post(affiliate_apply))
        .route("/affiliate/me", get(affiliate_me))
        .route("/affiliate/socials", axum::routing::put(affiliate_socials))
}

// ── operators ──────────────────────────────────────────────────

#[derive(Deserialize)]
struct ApplyOrg {
    name: String,
    abn: Option<String>,
    phone: Option<String>,
    notes: Option<String>,
}

async fn operator_apply(State(st): State<AppState>, c: Customer, Json(b): Json<ApplyOrg>) -> AppResult<Json<Value>> {
    if c.org_id.is_some() {
        return Err(AppError::unprocessable("already_member", "Your account already belongs to an operator"));
    }
    let name = b.name.trim();
    if name.is_empty() || name.len() > 160 {
        return Err(AppError::bad("invalid_name", "Business name is required"));
    }
    let abn = b.abn.map(|a| a.chars().filter(char::is_ascii_digit).collect::<String>());
    if abn.as_ref().is_some_and(|a| a.len() != 11) {
        return Err(AppError::bad("invalid_abn", "ABN must be 11 digits"));
    }
    let mut tx = st.db.begin().await?;
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO orgs (name, abn, contact_email, contact_phone, notes) VALUES ($1,$2,$3,$4,$5) RETURNING id",
    )
    .bind(name)
    .bind(&abn)
    .bind(&c.email)
    .bind(&b.phone)
    .bind(&b.notes)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO org_members (org_id, customer_id, role) VALUES ($1,$2,'org_admin')")
        .bind(id)
        .bind(c.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE customers SET org_id = $2 WHERE id = $1").bind(c.id).bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &c.ctx(), "org.apply", "org", Some(id.to_string()), None,
        Some(json!({"name": name, "abn": abn}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "status": "pending" })))
}

#[derive(Deserialize)]
struct PublicApply {
    business_name: String,
    abn: Option<String>,
    contact_name: Option<String>,
    email: String,
    phone: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    crew_size: Option<String>,
    website: Option<String>,
    message: Option<String>,
    /// Honeypot (S13): bots fill it.
    #[serde(default)]
    hp: String,
    /// Milliseconds spent filling the form; humans take > 3 s.
    t: Option<i64>,
}

/// Operators page form (no login needed). Creates a passwordless customer for the contact;
/// they sign in by magic link once approved.
async fn operator_apply_public(
    State(st): State<AppState>,
    client: auth::ClientInfo,
    auth::MaybeCustomer(c): auth::MaybeCustomer,
    Json(b): Json<PublicApply>,
) -> AppResult<Json<Value>> {
    if is_bot(&b.hp, b.t) {
        return Ok(Json(json!({ "ok": true, "status": "pending" })));
    }
    st.limits.forms.ip(client.ip)?;
    let email = b.email.trim().to_ascii_lowercase();
    if !valid_email(&email) {
        return Err(AppError::bad("invalid_email", "Enter a valid email"));
    }
    let name = b.business_name.trim();
    if name.is_empty() || name.len() > 160 {
        return Err(AppError::bad("invalid_name", "Business name is required"));
    }
    let abn = b.abn.as_deref().map(|a| a.chars().filter(char::is_ascii_digit).collect::<String>()).filter(|a| !a.is_empty());
    if abn.as_ref().is_some_and(|a| a.len() != 11) {
        return Err(AppError::bad("invalid_abn", "ABN must be 11 digits"));
    }
    let notes = [
        ("Contact", b.contact_name.as_deref()),
        ("Type", b.kind.as_deref()),
        ("Crew size", b.crew_size.as_deref()),
        ("Website", b.website.as_deref()),
        ("Message", b.message.as_deref()),
    ]
    .iter()
    .filter_map(|(k, v)| v.map(str::trim).filter(|v| !v.is_empty()).map(|v| format!("{k}: {}", v.chars().take(2000).collect::<String>())))
    .collect::<Vec<_>>()
    .join("\n");

    let mut tx = st.db.begin().await?;
    // Signed in → link now. Anonymous → only link a brand-new customer; an existing account
    // is linked on admin approval (an anonymous form must not modify someone else's account).
    let link: Option<Uuid> = match &c {
        Some(c) if c.org_id.is_some() => {
            return Err(AppError::unprocessable("already_member", "Your account already belongs to an operator"));
        }
        Some(c) => Some(c.id),
        None => sqlx::query_as::<_, (Uuid,)>(
            "INSERT INTO customers (email, name) VALUES ($1,$2) ON CONFLICT (email) DO NOTHING RETURNING id",
        )
        .bind(&email)
        .bind(b.contact_name.as_deref().map(str::trim))
        .fetch_optional(&mut *tx)
        .await?
        .map(|r| r.0),
    };
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO orgs (name, abn, contact_email, contact_phone, notes) VALUES ($1,$2,$3,$4,$5) RETURNING id",
    )
    .bind(name)
    .bind(&abn)
    .bind(&email)
    .bind(b.phone.as_deref().map(str::trim))
    .bind(&notes)
    .fetch_one(&mut *tx)
    .await?;
    if let Some(cid) = link {
        sqlx::query("INSERT INTO org_members (org_id, customer_id, role) VALUES ($1,$2,'org_admin')").bind(id).bind(cid).execute(&mut *tx).await?;
        sqlx::query("UPDATE customers SET org_id = $2 WHERE id = $1").bind(cid).bind(id).execute(&mut *tx).await?;
    }
    let ctx = match &c {
        Some(c) => c.ctx(),
        None => crate::audit::AuditCtx { actor_type: "customer", actor_id: link, actor_email: Some(email.clone()), ip: None, user_agent: None },
    };
    audit::record(&mut tx, &ctx, "org.apply", "org", Some(id.to_string()), None, Some(json!({"name": name, "abn": abn}))).await?;
    tx.commit().await?;
    let _ = st
        .mailer
        .send(crate::email::Email {
            to: &st.cfg.contact_inbox,
            subject: &format!("[Operator application] {name}"),
            html: &crate::email::layout("Operator application", &format!("<p>{}</p><pre>{}</pre>", crate::orders::html_escape(name), crate::orders::html_escape(&notes)), ""),
            text: &format!("{name}\n{notes}"),
            unsubscribe: None,
        })
        .await;
    Ok(Json(json!({ "id": id, "status": "pending" })))
}

/// Portal header: org name, payment terms, MOQ hint, discount note.
async fn operator_me(State(st): State<AppState>, c: Customer) -> AppResult<Json<Value>> {
    let org_id = c.org_id.ok_or(AppError::NotFound)?;
    let (name, status, pct, terms): (String, String, i32, Option<i32>) =
        sqlx::query_as("SELECT name, status, discount_pct, invoice_terms FROM orgs WHERE id = $1")
            .bind(org_id)
            .fetch_one(&st.db)
            .await?;
    let (moq, priced): (Option<i32>, i64) = sqlx::query_as("SELECT min(moq), count(*) FROM org_prices WHERE org_id = $1")
        .bind(org_id)
        .fetch_one(&st.db)
        .await?;
    let role: Option<(String,)> = sqlx::query_as("SELECT role FROM org_members WHERE org_id = $1 AND customer_id = $2")
        .bind(org_id)
        .bind(c.id)
        .fetch_optional(&st.db)
        .await?;
    let note = match (pct, priced) {
        (0, 0) => None,
        (p, 0) => Some(format!("{p}% off list on every item")),
        (0, n) => Some(format!("Contract prices on {n} items")),
        (p, n) => Some(format!("Contract prices on {n} items, {p}% off everything else")),
    };
    Ok(Json(json!({
        "id": org_id, "name": name, "status": status, "role": role.map(|r| r.0),
        "terms": terms.map(|t| format!("Net {t}")), "invoice_terms": terms,
        "moq": moq.unwrap_or(1), "discount_pct": pct, "discount_note": note,
    })))
}

async fn member_role(st: &AppState, c: &Customer) -> AppResult<(Uuid, String)> {
    let row: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT m.org_id, m.role FROM org_members m JOIN orgs o ON o.id = m.org_id WHERE m.customer_id = $1 AND o.status = 'approved'",
    )
    .bind(c.id)
    .fetch_optional(&st.db)
    .await?;
    row.ok_or(AppError::Forbidden)
}

async fn operator_org(State(st): State<AppState>, c: Customer) -> AppResult<Json<Value>> {
    let org_id = c.org_id.ok_or(AppError::NotFound)?;
    let org: (String, Option<String>, String, i32, Option<i32>, Option<i64>) = sqlx::query_as(
        "SELECT name, abn, status, discount_pct, invoice_terms, shipping_flat FROM orgs WHERE id = $1",
    )
    .bind(org_id)
    .fetch_one(&st.db)
    .await?;
    let members: Vec<(Uuid, String, Option<String>, String)> = sqlx::query_as(
        "SELECT c.id, c.email, c.name, m.role FROM org_members m JOIN customers c ON c.id = m.customer_id WHERE m.org_id = $1 ORDER BY c.email",
    )
    .bind(org_id)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({
        "id": org_id, "name": org.0, "abn": org.1, "status": org.2, "discount_pct": org.3,
        "invoice_terms": org.4, "shipping_flat": org.5.map(|a| Money::new(a, money::BASE)),
        "members": members.into_iter().map(|m| json!({"id": m.0, "email": m.1, "name": m.2, "role": m.3})).collect::<Vec<_>>(),
    })))
}

/// Bulk-order grid: every active product with variants at contract price + MOQ.
async fn operator_catalog(State(st): State<AppState>, c: Customer) -> AppResult<Json<Value>> {
    let (org, _) = member_role(&st, &c).await?;
    let mut pricing = Pricing::load(&st.db, money::BASE, Some(org)).await?;
    let ids: Vec<Uuid> = sqlx::query_as::<_, (Uuid,)>("SELECT id FROM products WHERE status = 'active' ORDER BY sort, title")
        .fetch_all(&st.db)
        .await?
        .into_iter()
        .map(|r| r.0)
        .collect();
    let summaries = catalog::summaries(&st.db, &mut pricing, &ids).await?;
    let variants = catalog::variants_for(&st.db, &ids).await?;
    let items: Vec<Value> = summaries
        .into_iter()
        .map(|s| {
            let vs: Vec<Value> = variants
                .iter()
                .filter(|v| v.product_id == s.id)
                .map(|v| {
                    let (price, compare_at) = pricing.variant(v);
                    json!({"id": v.id, "sku": v.sku, "options": v.options, "price": price, "compare_at": compare_at,
                           "stock": v.stock, "moq": pricing.moq(v.id)})
                })
                .collect();
            json!({"product": s, "variants": vs})
        })
        .collect();
    Ok(Json(json!({ "items": items })))
}

async fn operator_orders(State(st): State<AppState>, c: Customer) -> AppResult<Json<Value>> {
    let (org, _) = member_role(&st, &c).await?;
    let rows: Vec<OrderRow> =
        sqlx::query_as(&format!("SELECT {ORDER_COLS} FROM orders WHERE org_id = $1 ORDER BY created_at DESC LIMIT 200"))
            .bind(org)
            .fetch_all(&st.db)
            .await?;
    Ok(Json(json!({ "items": orders_json(&st, rows).await? })))
}

#[derive(Deserialize)]
struct MemberBody {
    email: String,
    role: Option<String>,
}

async fn add_member(State(st): State<AppState>, c: Customer, Json(b): Json<MemberBody>) -> AppResult<Json<Value>> {
    let (org, role) = member_role(&st, &c).await?;
    if role != "org_admin" {
        return Err(AppError::Forbidden);
    }
    let email = b.email.trim().to_ascii_lowercase();
    if !valid_email(&email) {
        return Err(AppError::bad("invalid_email", "Enter a valid email"));
    }
    let new_role = if b.role.as_deref() == Some("org_admin") { "org_admin" } else { "buyer" };
    let mut tx = st.db.begin().await?;
    // An org admin may create a brand-new buyer, or change roles within their own org, but must not
    // annex someone's existing account (their future orders would become visible to this org).
    let created: Option<(Uuid,)> = sqlx::query_as("INSERT INTO customers (email) VALUES ($1) ON CONFLICT (email) DO NOTHING RETURNING id")
        .bind(&email)
        .fetch_optional(&mut *tx)
        .await?;
    let cid = match created {
        Some((id,)) => id,
        None => {
            let (id, existing_org): (Uuid, Option<Uuid>) =
                sqlx::query_as("SELECT id, org_id FROM customers WHERE email = $1").bind(&email).fetch_one(&mut *tx).await?;
            if existing_org != Some(org) {
                return Err(AppError::unprocessable(
                    "existing_account",
                    "That email already has a Southstar account — ask us to link it to your organisation",
                ));
            }
            id
        }
    };
    sqlx::query("INSERT INTO org_members (org_id, customer_id, role) VALUES ($1,$2,$3) ON CONFLICT (org_id, customer_id) DO UPDATE SET role = EXCLUDED.role")
        .bind(org)
        .bind(cid)
        .bind(new_role)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE customers SET org_id = $2 WHERE id = $1").bind(cid).bind(org).execute(&mut *tx).await?;
    audit::record(&mut tx, &c.ctx(), "org.member_add", "org", Some(org.to_string()), None,
        Some(json!({"email": email, "role": new_role}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "id": cid })))
}

async fn remove_member(State(st): State<AppState>, c: Customer, Path(cid): Path<Uuid>) -> AppResult<Json<Value>> {
    let (org, role) = member_role(&st, &c).await?;
    if role != "org_admin" || cid == c.id {
        return Err(AppError::Forbidden);
    }
    let mut tx = st.db.begin().await?;
    sqlx::query("DELETE FROM org_members WHERE org_id = $1 AND customer_id = $2").bind(org).bind(cid).execute(&mut *tx).await?;
    sqlx::query("UPDATE customers SET org_id = NULL WHERE id = $1 AND org_id = $2").bind(cid).bind(org).execute(&mut *tx).await?;
    audit::record(&mut tx, &c.ctx(), "org.member_remove", "org", Some(org.to_string()), Some(json!({"customer_id": cid})), None).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

// ── affiliates ─────────────────────────────────────────────────

#[derive(Deserialize)]
struct AffApply {
    name: String,
    email: String,
    code: Option<String>,
    socials: Option<Value>,
    /// Flat form fields (FINANCE 30); merged into `socials`.
    instagram: Option<String>,
    tiktok: Option<String>,
    youtube: Option<String>,
    facebook: Option<String>,
    x: Option<String>,
    website: Option<String>,
    /// Legacy single-platform fields.
    platform: Option<String>,
    handle: Option<String>,
    audience: Option<String>,
    message: Option<String>,
    /// Honeypot (S13): bots fill it.
    #[serde(default)]
    hp: String,
    /// Milliseconds spent filling the form; humans take > 3 s.
    t: Option<i64>,
}

async fn affiliate_apply(
    State(st): State<AppState>,
    client: auth::ClientInfo,
    auth::MaybeCustomer(c): auth::MaybeCustomer,
    Json(b): Json<AffApply>,
) -> AppResult<Json<Value>> {
    if is_bot(&b.hp, b.t) {
        return Ok(Json(json!({ "ok": true, "status": "pending" })));
    }
    st.limits.forms.ip(client.ip)?;
    let email = b.email.trim().to_ascii_lowercase();
    if !valid_email(&email) || b.name.trim().is_empty() {
        return Err(AppError::bad("invalid_input", "Name and a valid email are required"));
    }
    let wanted: String = b
        .code
        .filter(|c| !c.trim().is_empty())
        .unwrap_or_else(|| b.name.clone())
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(16)
        .collect::<String>()
        .to_ascii_uppercase();
    if wanted.len() < 3 {
        return Err(AppError::bad("invalid_code", "Code must be at least 3 letters or numbers"));
    }
    let mut raw = b.socials.clone().filter(Value::is_object).unwrap_or_else(|| json!({}));
    for (k, v) in [("instagram", &b.instagram), ("tiktok", &b.tiktok), ("youtube", &b.youtube), ("facebook", &b.facebook), ("x", &b.x), ("website", &b.website)] {
        if let Some(v) = v.as_deref().filter(|s| !s.trim().is_empty()) {
            raw[k] = json!(v);
        }
    }
    if let (Some(p), Some(h)) = (b.platform.as_deref(), b.handle.as_deref().filter(|s| !s.trim().is_empty())) {
        let key = if p == "blog" || p == "other" { "website" } else { p };
        if crate::socials::PLATFORMS.contains(&key) && raw.get(key).is_none() {
            raw[key] = json!(h);
        }
    }
    let socials = crate::socials::normalize(&raw)?;
    if !crate::socials::has_link(&socials) {
        return Err(AppError::unprocessable("socials_required", "Add at least one social profile or website"));
    }
    let application = json!({ "audience": b.audience, "message": b.message.as_deref().map(|m| m.chars().take(2000).collect::<String>()) });
    let taken: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM affiliates WHERE code = $1 UNION SELECT id FROM discount_codes WHERE code = $1",
    )
    .bind(&wanted)
    .fetch_optional(&st.db)
    .await?;
    if taken.is_some() {
        return Err(AppError::unprocessable("code_taken", "That code is taken — try another"));
    }
    let mut tx = st.db.begin().await?;
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO affiliates (customer_id, name, email, code, socials, application, apply_ip) VALUES ($1,$2,$3,$4,$5,$6,$7::inet) RETURNING id",
    )
    .bind(c.as_ref().map(|c| c.id))
    .bind(b.name.trim())
    .bind(&email)
    .bind(&wanted)
    .bind(&socials)
    .bind(&application)
    .bind(client.ip.map(|i| i.to_string()))
    .fetch_one(&mut *tx)
    .await?;
    if let Some(c) = &c {
        audit::record(&mut tx, &c.ctx(), "affiliate.apply", "affiliate", Some(id.to_string()), None, Some(json!({"code": wanted}))).await?;
    }
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "code": wanted, "status": "pending" })))
}

async fn affiliate_me(State(st): State<AppState>, c: Customer) -> AppResult<Json<Value>> {
    let a: (Uuid, String, String, i32, i32, i64, Value) = sqlx::query_as(
        "SELECT id, code, status, buyer_discount_pct, commission_pct, clicks, socials FROM affiliates
         WHERE customer_id = $1 OR (lower(email) = lower($2) AND $3) LIMIT 1",
    )
    .bind(c.id)
    .bind(&c.email)
    .bind(crate::routes::account::verified(&st, &c).await?)
    .fetch_optional(&st.db)
    .await?
    .ok_or(AppError::NotFound)?;
    let sums: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT status, count(*), COALESCE(sum(amount),0)::bigint FROM affiliate_commissions WHERE affiliate_id = $1 GROUP BY status",
    )
    .bind(a.0)
    .fetch_all(&st.db)
    .await?;
    let recent: Vec<(i64, i64, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT o.number, ac.amount, ac.status, ac.created_at FROM affiliate_commissions ac JOIN orders o ON o.id = ac.order_id
         WHERE ac.affiliate_id = $1 ORDER BY ac.created_at DESC LIMIT 50",
    )
    .bind(a.0)
    .fetch_all(&st.db)
    .await?;
    let payouts: Vec<(i64, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT amount, reference, paid_at FROM affiliate_payouts WHERE affiliate_id = $1 ORDER BY paid_at DESC",
    )
    .bind(a.0)
    .fetch_all(&st.db)
    .await?;
    let orders: i64 = sums.iter().filter(|s| s.0 != "reversed").map(|s| s.1).sum();
    let by = |k: &str| Money::new(sums.iter().find(|s| s.0 == k).map(|s| s.2).unwrap_or(0), money::BASE);
    let (revenue,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(o.total_aud),0)::bigint FROM affiliate_commissions c JOIN orders o ON o.id = c.order_id
         WHERE c.affiliate_id = $1 AND c.status <> 'reversed'",
    )
    .bind(a.0)
    .fetch_one(&st.db)
    .await?;
    Ok(Json(json!({
        "discount_percent": a.3, "commission_percent": a.4, "revenue": Money::new(revenue, money::BASE),
        "pending": by("held"), "payable": by("payable"), "paid": by("paid"),
        "socials": a.6,
        "code": a.1, "status": a.2, "buyer_discount_pct": a.3, "commission_pct": a.4, "clicks": a.5, "orders": orders,
        "link": format!("{}/?ref={}", st.cfg.site_url, a.1),
        "earnings": { "held": by("held"), "payable": by("payable"), "paid": by("paid"), "reversed": by("reversed") },
        "recent": recent.into_iter().map(|r| json!({"order_number": r.0, "amount": Money::new(r.1, money::BASE), "status": r.2, "at": r.3})).collect::<Vec<_>>(),
        "payouts": payouts.into_iter().map(|p| json!({
            "period": p.2.format("%b %Y").to_string(), "amount": Money::new(p.0, money::BASE), "reference": p.1, "paid_at": p.2
        })).collect::<Vec<_>>(),
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SocialsIn {
    socials: Value,
}

/// FINANCE 30: the affiliate edits their own socials from the dashboard.
async fn affiliate_socials(State(st): State<AppState>, c: Customer, Json(b): Json<SocialsIn>) -> AppResult<Json<Value>> {
    st.limits.forms.ip(c.client.ip)?;
    let socials = crate::socials::normalize(&b.socials)?;
    if !crate::socials::has_link(&socials) {
        return Err(AppError::unprocessable("socials_required", "Keep at least one social profile or website"));
    }
    let verified = crate::routes::account::verified(&st, &c).await?;
    let mut tx = st.db.begin().await?;
    let row: Option<(Uuid, Value)> = sqlx::query_as(
        "SELECT id, socials FROM affiliates WHERE customer_id = $1 OR (lower(email) = lower($2) AND $3) LIMIT 1 FOR UPDATE",
    )
    .bind(c.id)
    .bind(&c.email)
    .bind(verified)
    .fetch_optional(&mut *tx)
    .await?;
    let (id, before) = row.ok_or(AppError::NotFound)?;
    sqlx::query("UPDATE affiliates SET socials = $2 WHERE id = $1").bind(id).bind(&socials).execute(&mut *tx).await?;
    audit::record(&mut tx, &c.ctx(), "affiliate.socials_update", "affiliate", Some(id.to_string()), Some(json!({"socials": before})),
        Some(json!({"socials": socials}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "socials": socials })))
}
