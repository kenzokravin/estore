//! Admin partners (phase-2 shapes): affiliates (+commissions, payouts), operator orgs, returns/refund approvals.

use axum::{
    extract::{Path, Query, State},
    response::Response,
    routing::{delete, get, post},
    Json, Router,
};
use chrono::{DateTime, Months, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{csv_cell, csv_response, ok};
use crate::{
    audit,
    auth::{self, AdminUser},
    email::{self, Email},
    error::{AppError, AppResult},
    ledger,
    orders::html_escape,
    refunds, settings,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/affiliates", get(list_affiliates))
        .route("/affiliates/flags", get(affiliate_flags))
        .route("/affiliates/payouts.csv", get(payouts_csv))
        .route("/affiliates/payouts/mark-paid", post(mark_paid))
        .route("/affiliates/{id}", get(get_affiliate).put(update_affiliate))
        .route("/affiliates/{id}/commissions", get(commissions))
        .route("/orgs", get(list_orgs))
        .route("/orgs/{id}", get(get_org).put(update_org))
        .route("/orgs/{id}/members", post(add_member))
        .route("/orgs/{id}/members/{mid}", delete(remove_member))
        .route("/returns", get(list_returns))
        .route("/returns/{id}/approve", post(approve_return))
        .route("/returns/{id}/reject", post(reject_return))
}

#[derive(Deserialize)]
struct StatusQ {
    status: Option<String>,
}

// ── affiliates (admin; payouts superadmin) ─────────────────────────────────────────

const AFF_SQL: &str = "
    SELECT jsonb_build_object('id', f.id, 'name', f.name, 'email', f.email, 'code', f.code, 'status', f.status,
        'socials', f.socials, 'application', f.application, 'created_at', f.created_at, 'customer_id', f.customer_id,
        'discount_pct', f.buyer_discount_pct, 'commission_pct', f.commission_pct, 'clicks', f.clicks,
        'orders', COALESCE(s.orders, 0), 'revenue_aud', COALESCE(s.revenue, 0),
        'pending_aud', COALESCE(s.held, 0), 'payable_aud', COALESCE(s.payable, 0), 'paid_aud', COALESCE(s.paid, 0))
    FROM affiliates f LEFT JOIN (
        SELECT c.affiliate_id, count(*) FILTER (WHERE c.status <> 'reversed') AS orders,
               sum(o.total_aud) FILTER (WHERE c.status <> 'reversed') AS revenue,
               sum(c.amount) FILTER (WHERE c.status = 'held') AS held,
               sum(c.amount) FILTER (WHERE c.status = 'payable') AS payable,
               sum(c.amount) FILTER (WHERE c.status = 'paid') AS paid
        FROM affiliate_commissions c JOIN orders o ON o.id = c.order_id GROUP BY 1) s ON s.affiliate_id = f.id";

/// Webmail domains: sharing one with an affiliate says nothing.
const FREE_MAIL: &[&str] = &[
    "gmail.com", "googlemail.com", "outlook.com", "hotmail.com", "live.com", "msn.com", "yahoo.com", "yahoo.com.au",
    "icloud.com", "me.com", "mac.com", "bigpond.com", "bigpond.net.au", "optusnet.com.au", "proton.me", "protonmail.com",
    "aol.com", "fastmail.com", "tpg.com.au", "iinet.net.au",
];

/// S3 fraud report: affiliates with a refund rate > 30 % (≥ 5 orders), referred orders from the
/// affiliate's own network (/24 IPv4, /48 IPv6 — affiliate IPs = application IP + their customer
/// sign-ins) or own (non-webmail) email domain, and blocked self-referral attempts.
async fn affiliate_flags(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '30s'").execute(&mut *tx).await?;
    let rows: Vec<(Uuid, String, String, String, String, i64, i64, i64, i64, i64)> = sqlx::query_as(
        "WITH net AS (
             SELECT id AS affiliate_id, network(set_masklen(apply_ip, CASE WHEN family(apply_ip) = 4 THEN 24 ELSE 48 END)) AS n
               FROM affiliates WHERE apply_ip IS NOT NULL
             UNION
             SELECT f.id, network(set_masklen(l.ip, CASE WHEN family(l.ip) = 4 THEN 24 ELSE 48 END))
               FROM affiliates f JOIN login_events l ON l.subject_type = 'customer' AND l.subject_id = f.customer_id
              WHERE l.success AND l.ip IS NOT NULL
         ),
         o AS (
             SELECT o.id, o.affiliate_id, o.status, split_part(lower(o.email), '@', 2) AS domain, o.flag,
                    CASE WHEN o.ip IS NULL THEN NULL ELSE network(set_masklen(o.ip, CASE WHEN family(o.ip) = 4 THEN 24 ELSE 48 END)) END AS n
               FROM orders o
              WHERE o.affiliate_id IS NOT NULL AND o.status NOT IN ('pending','pending_invoice','failed','cancelled')
         ),
         agg AS (
             SELECT f.id, f.name, f.email, f.code, f.status,
                    count(o.id) FILTER (WHERE o.flag IS NULL OR o.flag NOT LIKE '%self_referral%') AS orders,
                    count(o.id) FILTER (WHERE o.status IN ('refunded','partially_refunded')
                                          AND (o.flag IS NULL OR o.flag NOT LIKE '%self_referral%')) AS refunded,
                    count(o.id) FILTER (WHERE o.n IS NOT NULL AND EXISTS (SELECT 1 FROM net WHERE net.affiliate_id = f.id AND net.n = o.n)) AS same_network,
                    count(o.id) FILTER (WHERE o.domain = split_part(lower(f.email), '@', 2) AND NOT (o.domain = ANY($1))) AS same_domain,
                    count(o.id) FILTER (WHERE o.flag LIKE '%self_referral%') AS self_referral
               FROM affiliates f LEFT JOIN o ON o.affiliate_id = f.id
              GROUP BY f.id
         )
         SELECT id, name, email, code, status, orders, refunded, same_network, same_domain, self_referral FROM agg
          WHERE (orders >= 5 AND refunded * 100 > orders * 30) OR same_network > 0 OR same_domain > 0 OR self_referral > 0
          ORDER BY self_referral + same_network + same_domain DESC, refunded DESC",
    )
    .bind(FREE_MAIL)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "items": rows.iter().map(|r| {
        let rate = if r.5 > 0 { (r.6 as f64 * 1000.0 / r.5 as f64).round() / 10.0 } else { 0.0 };
        let mut reasons = vec![];
        if r.5 >= 5 && r.6 * 100 > r.5 * 30 { reasons.push("refund_rate"); }
        if r.7 > 0 { reasons.push("same_network"); }
        if r.8 > 0 { reasons.push("same_email_domain"); }
        if r.9 > 0 { reasons.push("self_referral"); }
        json!({
            "id": r.0, "name": r.1, "email": r.2, "code": r.3, "status": r.4, "orders": r.5, "refunded": r.6,
            "refund_rate_pct": rate, "same_network_orders": r.7, "same_domain_orders": r.8, "self_referral_blocked": r.9,
            "reasons": reasons,
        })
    }).collect::<Vec<_>>() })))
}

async fn list_affiliates(State(st): State<AppState>, a: AdminUser, Query(q): Query<StatusQ>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let rows: Vec<(Value,)> = sqlx::query_as(&format!(
        "{AFF_SQL} WHERE ($1::text IS NULL OR f.status = $1) ORDER BY (f.status = 'pending') DESC, f.created_at DESC"
    ))
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn aff_json(conn: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let (v,): (Value,) = sqlx::query_as(&format!("{AFF_SQL} WHERE f.id = $1")).bind(id).fetch_optional(conn).await?.ok_or(AppError::NotFound)?;
    Ok(v)
}

async fn get_affiliate(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut c = st.db.acquire().await?;
    Ok(Json(aff_json(&mut c, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AffUpdate {
    status: Option<String>,
    discount_pct: Option<i32>,
    commission_pct: Option<i32>,
    code: Option<String>,
    /// FINANCE 30: normalised + host-allowlisted (`socials::normalize`).
    socials: Option<Value>,
}

async fn update_affiliate(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<AffUpdate>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    if b.status.as_deref().is_some_and(|s| !["pending", "approved", "rejected", "suspended"].contains(&s))
        || b.discount_pct.is_some_and(|p| !(0..=100).contains(&p))
        || b.commission_pct.is_some_and(|p| !(0..=100).contains(&p))
    {
        return Err(AppError::bad("invalid_affiliate", "Check status and percentages (0–100)"));
    }
    let code = b.code.as_deref().map(|c| c.trim().to_ascii_uppercase());
    if code.as_deref().is_some_and(|c| c.len() < 3 || !c.chars().all(|ch| ch.is_ascii_alphanumeric())) {
        return Err(AppError::bad("invalid_code", "Codes are 3+ letters or numbers"));
    }
    let socials = b.socials.as_ref().map(crate::socials::normalize).transpose()?;
    let mut tx = st.db.begin().await?;
    let before = aff_json(&mut tx, id).await?;
    let old_code = before["code"].as_str().unwrap_or_default().to_string();
    sqlx::query(
        "UPDATE affiliates SET status = COALESCE($2, status), buyer_discount_pct = COALESCE($3, buyer_discount_pct),
           commission_pct = COALESCE($4, commission_pct), code = COALESCE($5, code), socials = COALESCE($6, socials) WHERE id = $1",
    )
    .bind(id)
    .bind(&b.status)
    .bind(b.discount_pct)
    .bind(b.commission_pct)
    .bind(&code)
    .bind(&socials)
    .execute(&mut *tx)
    .await?;
    let after = aff_json(&mut tx, id).await?;
    // The affiliate's buyer code lives in discount_codes (we mirror it to a Stripe coupon at checkout).
    let new_code = after["code"].as_str().unwrap_or_default().to_string();
    let pct = after["discount_pct"].as_i64().unwrap_or(0);
    let active = after["status"] == "approved" && pct > 0;
    sqlx::query("UPDATE discount_codes SET code = $2, value = $3, active = $4 WHERE affiliate_id = $1 AND code = $5")
        .bind(id)
        .bind(&new_code)
        .bind(pct)
        .bind(active)
        .bind(&old_code)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO discount_codes (code, kind, value, source, affiliate_id, active, per_customer_limit)
         VALUES ($1, 'percent', $2, 'affiliate', $3, $4, 1) ON CONFLICT (code) DO NOTHING",
    )
    .bind(&new_code)
    .bind(pct)
    .bind(id)
    .bind(active)
    .execute(&mut *tx)
    .await?;
    let action = if before["status"] != after["status"] { format!("affiliate.{}", after["status"].as_str().unwrap_or("update")) } else { "affiliate.update".into() };
    audit::record(&mut tx, &a.ctx(), &action, "affiliate", Some(id.to_string()), Some(before), Some(after)).await?;
    tx.commit().await?;
    Ok(ok())
}

async fn commissions(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let rows: Vec<(i64, DateTime<Utc>, i64, String)> = sqlx::query_as(
        "SELECT o.number, c.created_at, c.amount, c.status FROM affiliate_commissions c JOIN orders o ON o.id = c.order_id
         WHERE c.affiliate_id = $1 ORDER BY c.created_at DESC LIMIT 500",
    )
    .bind(id)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.iter().map(|r| json!({
        "order_number": r.0, "at": r.1, "amount_aud": r.2, "status": if r.3 == "held" { "pending" } else { r.3.as_str() }
    })).collect::<Vec<_>>() })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PeriodQ {
    period: Option<String>,
}

/// Payable commissions whose hold ended by the end of `period` (YYYY-MM; default last month).
fn period_end(period: Option<&str>) -> AppResult<(String, DateTime<Utc>)> {
    let p = match period {
        Some(p) => p.to_string(),
        None => {
            let d = Utc::now().date_naive().checked_sub_months(Months::new(1)).unwrap_or_default();
            d.format("%Y-%m").to_string()
        }
    };
    let start = NaiveDate::parse_from_str(&format!("{p}-01"), "%Y-%m-%d").map_err(|_| AppError::bad("invalid_period", "Use YYYY-MM"))?;
    let end = start.checked_add_months(Months::new(1)).unwrap_or(start).and_hms_opt(0, 0, 0).unwrap_or_default().and_utc();
    Ok((p, end))
}

async fn payouts_csv(State(st): State<AppState>, a: AdminUser, Query(q): Query<PeriodQ>) -> AppResult<Response> {
    a.require_super()?;
    let (p, end) = period_end(q.period.as_deref())?;
    let rows: Vec<(String, String, String, Option<Value>, i64)> = sqlx::query_as(
        "SELECT f.name, f.email, f.code, f.payout_details, sum(c.amount)::bigint
         FROM affiliates f JOIN affiliate_commissions c ON c.affiliate_id = f.id
         WHERE c.status = 'payable' AND c.payable_at < $1 GROUP BY f.id HAVING sum(c.amount) > 0 ORDER BY f.name",
    )
    .bind(end)
    .fetch_all(&st.db)
    .await?;
    let mut out = String::from("name,email,code,bsb,account,amount\n");
    for r in rows {
        let pd = r.3.unwrap_or(Value::Null);
        let cells = [r.0, r.1, r.2, pd["bsb"].as_str().unwrap_or_default().into(), pd["account"].as_str().unwrap_or_default().into(),
            format!("{:.2}", r.4 as f64 / 100.0)];
        out.push_str(&cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    Ok(csv_response(&format!("affiliate-payouts-{p}.csv"), out))
}

async fn mark_paid(State(st): State<AppState>, a: AdminUser, Json(q): Json<PeriodQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    let (p, end) = period_end(q.period.as_deref())?;
    let mut tx = st.db.begin().await?;
    // Lock the rows, then aggregate (FOR UPDATE can't be combined with GROUP BY).
    sqlx::query("SELECT id FROM affiliate_commissions WHERE status = 'payable' AND payable_at < $1 FOR UPDATE")
        .bind(end)
        .execute(&mut *tx)
        .await?;
    let due: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT affiliate_id, sum(amount)::bigint FROM affiliate_commissions WHERE status = 'payable' AND payable_at < $1
         GROUP BY 1 HAVING sum(amount) > 0",
    )
    .bind(end)
    .fetch_all(&mut *tx)
    .await?;
    let mut total = 0i64;
    for (aff, amount) in &due {
        let (pid,): (Uuid,) = sqlx::query_as("INSERT INTO affiliate_payouts (affiliate_id, amount, reference, period) VALUES ($1,$2,$3,$3) RETURNING id")
            .bind(aff)
            .bind(amount)
            .bind(&p)
            .fetch_one(&mut *tx)
            .await?;
        sqlx::query("UPDATE affiliate_commissions SET status = 'paid', payout_id = $3 WHERE affiliate_id = $1 AND status = 'payable' AND payable_at < $2")
            .bind(aff)
            .bind(end)
            .bind(pid)
            .execute(&mut *tx)
            .await?;
        ledger::post(&mut tx, "affiliate_payout", &pid.to_string(), None, &format!("Affiliate payout {p}"),
            &[(ledger::COMMISSION_PAYABLE, *amount), (ledger::BANK, -amount)]).await?;
        total += amount;
    }
    audit::record(&mut tx, &a.ctx(), "affiliate.payout", "affiliate", None, None, Some(json!({"period": p, "count": due.len(), "total_aud": total}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "count": due.len(), "total_aud": total })))
}

// ── orgs (admin) ───────────────────────────────────────────────

fn terms_label(t: Option<i32>) -> &'static str {
    match t {
        Some(14) => "net14",
        Some(t) if t > 0 => "net30",
        _ => "card",
    }
}

async fn list_orgs(State(st): State<AppState>, a: AdminUser, Query(q): Query<StatusQ>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let rows: Vec<(Uuid, String, Option<String>, String, Option<String>, i64, i64, i64, Option<i32>)> = sqlx::query_as(
        "SELECT g.id, g.name, g.abn, g.status, g.type,
                (SELECT count(*) FROM org_members m WHERE m.org_id = g.id),
                (SELECT count(*) FROM orders o WHERE o.org_id = g.id),
                (SELECT COALESCE(sum(total_aud),0)::bigint FROM orders o WHERE o.org_id = g.id AND o.status NOT IN ('pending','cancelled')),
                g.invoice_terms
         FROM orgs g WHERE ($1::text IS NULL OR g.status = $1) ORDER BY (g.status = 'pending') DESC, g.created_at DESC",
    )
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.iter().map(|r| json!({
        "id": r.0, "name": r.1, "abn": r.2, "status": r.3, "type": r.4, "members": r.5, "orders": r.6, "revenue_aud": r.7, "terms": terms_label(r.8)
    })).collect::<Vec<_>>() })))
}

async fn org_json(conn: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let (name, abn, status, kind, email, phone, website, terms, pct, moq): (String, Option<String>, String, Option<String>, String, Option<String>, Option<String>, Option<i32>, i32, i32) =
        sqlx::query_as("SELECT name, abn, status, type, contact_email, contact_phone, website, invoice_terms, discount_pct, moq FROM orgs WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?
            .ok_or(AppError::NotFound)?;
    let members: Vec<(Uuid, String, Option<String>, String)> = sqlx::query_as(
        "SELECT c.id, c.email, c.name, m.role FROM org_members m JOIN customers c ON c.id = m.customer_id WHERE m.org_id = $1 ORDER BY c.email",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let prices: Vec<(Uuid, String, Value, String, i64, Option<i64>)> = sqlx::query_as(
        "SELECT v.id, v.sku, v.options, p.title, v.price, op.price FROM variants v JOIN products p ON p.id = v.product_id
         LEFT JOIN org_prices op ON op.variant_id = v.id AND op.org_id = $1
         WHERE p.status = 'active' OR op.price IS NOT NULL ORDER BY p.title, v.position",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(json!({
        "id": id, "name": name, "abn": abn, "status": status, "type": kind, "contact_email": email, "phone": phone, "website": website,
        "terms": terms_label(terms), "discount_pct": pct, "moq": moq,
        "members": members.iter().map(|m| json!({"id": m.0, "email": m.1, "name": m.2, "role": m.3})).collect::<Vec<_>>(),
        "prices": prices.iter().map(|p| {
            let opts = p.2.as_object().map(|o| o.values().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" / ")).unwrap_or_default();
            json!({"variant_id": p.0, "sku": p.1, "label": format!("{} — {opts}", p.3), "base_aud": p.4, "contract_aud": p.5})
        }).collect::<Vec<_>>(),
    }))
}

async fn get_org(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut c = st.db.acquire().await?;
    Ok(Json(org_json(&mut c, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PriceIn {
    variant_id: Uuid,
    contract_aud: Option<i64>,
    #[serde(default, rename = "sku")]
    _sku: Option<serde::de::IgnoredAny>,
    #[serde(default, rename = "label")]
    _label: Option<serde::de::IgnoredAny>,
    #[serde(default, rename = "base_aud")]
    _base_aud: Option<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberRole {
    id: Uuid,
    role: String,
    #[serde(default, rename = "email")]
    _email: Option<serde::de::IgnoredAny>,
    #[serde(default, rename = "name")]
    _name: Option<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OrgUpdate {
    #[serde(default, rename = "id")]
    _id: Option<serde::de::IgnoredAny>,
    name: Option<String>,
    abn: Option<String>,
    status: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    contact_email: Option<String>,
    phone: Option<String>,
    website: Option<String>,
    terms: Option<String>,
    discount_pct: Option<i32>,
    moq: Option<i32>,
    prices: Option<Vec<PriceIn>>,
    members: Option<Vec<MemberRole>>,
}

async fn update_org(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(o): Json<OrgUpdate>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    if o.status.as_deref().is_some_and(|s| !["pending", "approved", "rejected", "suspended"].contains(&s))
        || o.discount_pct.is_some_and(|p| !(0..=100).contains(&p))
        || o.moq.is_some_and(|m| m < 1)
    {
        return Err(AppError::bad("invalid_org", "Check status, discount (0–100) and MOQ (≥ 1)"));
    }
    let terms: Option<Option<i32>> = match o.terms.as_deref() {
        None => None,
        Some("card") => Some(None),
        Some("net14") => Some(Some(14)),
        Some("net30") => Some(Some(30)),
        Some(_) => return Err(AppError::bad("invalid_terms", "Terms must be card, net14 or net30")),
    };
    let mut tx = st.db.begin().await?;
    let before = org_json(&mut tx, id).await?;
    sqlx::query(
        "UPDATE orgs SET name = COALESCE($2, name), abn = COALESCE($3, abn), status = COALESCE($4, status), type = COALESCE($5, type),
           contact_email = COALESCE($6, contact_email), contact_phone = COALESCE($7, contact_phone), website = COALESCE($8, website),
           invoice_terms = CASE WHEN $9 THEN $10 ELSE invoice_terms END, discount_pct = COALESCE($11, discount_pct), moq = COALESCE($12, moq)
         WHERE id = $1",
    )
    .bind(id)
    .bind(o.name.as_deref().map(str::trim))
    .bind(&o.abn)
    .bind(&o.status)
    .bind(&o.kind)
    .bind(o.contact_email.as_deref().map(str::trim))
    .bind(&o.phone)
    .bind(&o.website)
    .bind(terms.is_some())
    .bind(terms.flatten())
    .bind(o.discount_pct)
    .bind(o.moq)
    .execute(&mut *tx)
    .await?;
    if let Some(prices) = &o.prices {
        sqlx::query("DELETE FROM org_prices WHERE org_id = $1").bind(id).execute(&mut *tx).await?;
        let moq = o.moq.or(before["moq"].as_i64().map(|m| m as i32)).unwrap_or(1);
        for p in prices.iter().filter(|p| p.contract_aud.is_some()) {
            let price = p.contract_aud.unwrap_or(0);
            if price < 0 {
                return Err(AppError::bad("invalid_price", "Contract prices must be ≥ 0"));
            }
            sqlx::query("INSERT INTO org_prices (org_id, variant_id, price, moq) VALUES ($1,$2,$3,$4)")
                .bind(id)
                .bind(p.variant_id)
                .bind(price)
                .bind(moq)
                .execute(&mut *tx)
                .await?;
        }
    }
    if let Some(members) = &o.members {
        for m in members {
            if m.role != "org_admin" && m.role != "buyer" {
                return Err(AppError::bad("invalid_role", "Role must be org_admin or buyer"));
            }
            sqlx::query("UPDATE org_members SET role = $3 WHERE org_id = $1 AND customer_id = $2").bind(id).bind(m.id).bind(&m.role).execute(&mut *tx).await?;
        }
    }
    let approved_now = before["status"] != "approved" && o.status.as_deref() == Some("approved");
    if approved_now {
        // Anonymous applications are linked on approval (never by the form itself).
        let email = o.contact_email.clone().or_else(|| before["contact_email"].as_str().map(str::to_string)).unwrap_or_default();
        let (members,): (i64,) = sqlx::query_as("SELECT count(*) FROM org_members WHERE org_id = $1").bind(id).fetch_one(&mut *tx).await?;
        if members == 0 && !email.is_empty() {
            let (cid,): (Uuid,) = sqlx::query_as(
                "INSERT INTO customers (email) VALUES (lower($1)) ON CONFLICT (email) DO UPDATE SET email = EXCLUDED.email RETURNING id",
            )
            .bind(email.trim())
            .fetch_one(&mut *tx)
            .await?;
            let r = sqlx::query("UPDATE customers SET org_id = $2 WHERE id = $1 AND org_id IS NULL").bind(cid).bind(id).execute(&mut *tx).await?;
            if r.rows_affected() > 0 {
                sqlx::query("INSERT INTO org_members (org_id, customer_id, role) VALUES ($1,$2,'org_admin') ON CONFLICT DO NOTHING")
                    .bind(id)
                    .bind(cid)
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }
    let after = org_json(&mut tx, id).await?;
    let action = if before["status"] != after["status"] { format!("org.{}", after["status"].as_str().unwrap_or("update")) } else { "org.update".into() };
    audit::record(&mut tx, &a.ctx(), &action, "org", Some(id.to_string()), Some(before), Some(after.clone())).await?;
    tx.commit().await?;
    if approved_now {
        let inner = format!(
            "<h1 style=\"font-family:'Inter Tight',Arial;text-transform:uppercase;font-size:24px\">You're Approved</h1>
             <p>{} now has a Southstar operator account. Sign in with your email to see contract pricing and bulk ordering.</p>
             <p><a href=\"{}/account/operator\" style=\"color:#0a0a0a\">Open the operator portal →</a></p>",
            html_escape(after["name"].as_str().unwrap_or_default()),
            st.cfg.site_url
        );
        let to = after["contact_email"].as_str().unwrap_or_default().to_string();
        let _ = st.mailer.send(Email { to: &to, subject: "Your Southstar operator account is approved",
            html: &email::layout("Approved", &inner, ""), text: "Your Southstar operator account is approved.", unsubscribe: None }).await;
    }
    Ok(ok())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddMember {
    email: String,
    role: String,
}

async fn add_member(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<AddMember>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let email = b.email.trim().to_ascii_lowercase();
    if !crate::routes::subscribe::valid_email(&email) || (b.role != "org_admin" && b.role != "buyer") {
        return Err(AppError::bad("invalid_member", "Valid email and role (org_admin or buyer) required"));
    }
    let mut tx = st.db.begin().await?;
    let (cid, name, existing): (Uuid, Option<String>, Option<Uuid>) = sqlx::query_as(
        "INSERT INTO customers (email) VALUES ($1) ON CONFLICT (email) DO UPDATE SET email = EXCLUDED.email RETURNING id, name, org_id",
    )
    .bind(&email)
    .fetch_one(&mut *tx)
    .await?;
    if existing.is_some_and(|o| o != id) {
        return Err(AppError::unprocessable("other_org", "That person belongs to another operator"));
    }
    sqlx::query("INSERT INTO org_members (org_id, customer_id, role) VALUES ($1,$2,$3) ON CONFLICT (org_id, customer_id) DO UPDATE SET role = EXCLUDED.role")
        .bind(id)
        .bind(cid)
        .bind(&b.role)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE customers SET org_id = $2 WHERE id = $1").bind(cid).bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), "org.member_add", "org", Some(id.to_string()), None, Some(json!({"email": email, "role": b.role}))).await?;
    tx.commit().await?;
    // Invite = one-time sign-in link.
    let token = auth::random_token();
    sqlx::query("INSERT INTO magic_links (token_hash, email, expires_at) VALUES ($1,$2, now() + interval '7 days')")
        .bind(auth::hash_token(&token))
        .bind(&email)
        .execute(&st.db)
        .await?;
    let link = format!("{}/api/account/magic?token={token}&next=%2Faccount%2Foperator", st.cfg.site_url);
    let inner = format!("<p>You've been added to an operator account on Southstar.</p><p><a href=\"{link}\" style=\"color:#0a0a0a\">Accept invite →</a></p>");
    let _ = st.mailer.send(Email { to: &email, subject: "You're invited to a Southstar operator account",
        html: &email::layout("Invite", &inner, ""), text: &format!("Accept: {link}"), unsubscribe: None }).await;
    Ok(Json(json!({ "id": cid, "email": email, "name": name, "role": b.role })))
}

async fn remove_member(State(st): State<AppState>, a: AdminUser, Path((id, mid)): Path<(Uuid, Uuid)>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    let r = sqlx::query("DELETE FROM org_members WHERE org_id = $1 AND customer_id = $2").bind(id).bind(mid).execute(&mut *tx).await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    sqlx::query("UPDATE customers SET org_id = NULL WHERE id = $1 AND org_id = $2").bind(mid).bind(id).execute(&mut *tx).await?;
    auth::revoke_customer(&mut tx, mid).await?;
    audit::record(&mut tx, &a.ctx(), "org.member_remove", "org", Some(id.to_string()), Some(json!({"customer_id": mid})), None).await?;
    tx.commit().await?;
    Ok(ok())
}

// ── returns / refund approvals ─────────────────────────────────

async fn list_returns(State(st): State<AppState>, a: AdminUser, Query(q): Query<StatusQ>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let fin = settings::finance(&st.db).await?;
    let rows: Vec<(Uuid, Uuid, i64, String, i64, Option<String>, String, DateTime<Utc>, Option<String>, bool, i64)> = sqlx::query_as(
        "SELECT r.id, r.order_id, o.number, o.email, r.amount_aud, r.reason, r.status, r.created_at, r.requested_by, r.repeat_flag,
                COALESCE((SELECT sum(p.amount_aud) FROM refund_requests p
                          WHERE p.order_id = r.order_id AND p.id <> r.id AND p.status IN ('approved','processed')), 0)::bigint
         FROM refund_requests r JOIN orders o ON o.id = r.order_id
         WHERE ($1::text IS NULL OR r.status = $1) ORDER BY (r.status = 'pending') DESC, r.created_at DESC LIMIT 200",
    )
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({
        "auto_approve_max_aud": fin.refund_auto_approve_max_aud,
        "items": rows.iter().map(|r| json!({
            "id": r.0, "order_id": r.1, "order_number": r.2, "customer_email": r.3, "amount_aud": r.4, "reason": r.5,
            "status": r.6, "requested_at": r.7, "requested_by": r.8,
            "needs_approval": refunds::needs_approval(r.4 + r.10, r.9, &fin), "repeat_flag": r.9,
        })).collect::<Vec<_>>(),
    })))
}

async fn approve_return(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    if refunds::requires_superadmin(&st, id).await? {
        if !a.is_super() {
            return Err(AppError::ForbiddenCode("superadmin_required", "This refund needs superadmin approval".into()));
        }
        a.require_step_up()?;
    }
    refunds::process(&st, id, &a.ctx()).await?;
    Ok(ok())
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RejectIn {
    note: Option<String>,
}

async fn reject_return(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, body: Option<Json<RejectIn>>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let note = body.and_then(|b| b.0.note).unwrap_or_default();
    let mut tx = st.db.begin().await?;
    let row: Option<(Uuid, String, i64)> = sqlx::query_as(
        "UPDATE refund_requests r SET status = 'rejected', note = $2, approved_by = $3, decided_at = now()
         FROM orders o WHERE o.id = r.order_id AND r.id = $1 AND r.status = 'pending' RETURNING r.order_id, o.email, o.number",
    )
    .bind(id)
    .bind(&note)
    .bind(&a.email)
    .fetch_optional(&mut *tx)
    .await?;
    let (order_id, email, number) = row.ok_or_else(|| AppError::Conflict("already_decided", "This refund isn't pending".into()))?;
    crate::orders::event(&mut tx, order_id, "refund_rejected", json!({"note": note}), &a.ctx()).await?;
    audit::record(&mut tx, &a.ctx(), "refund.reject", "refund", Some(id.to_string()), Some(json!({"status": "pending"})),
        Some(json!({"status": "rejected", "note": note}))).await?;
    tx.commit().await?;
    let inner = format!(
        "<p>We've reviewed your return request for order #{number} and can't approve it.</p>{}<p>Reply to this email if you have questions.</p>",
        if note.is_empty() { String::new() } else { format!("<p>{}</p>", html_escape(&note)) }
    );
    let _ = st.mailer.send(Email { to: &email, subject: &format!("Update on your return for order #{number}"),
        html: &email::layout("Return update", &inner, ""), text: &format!("Return for #{number} not approved. {note}"), unsubscribe: None }).await;
    Ok(ok())
}
