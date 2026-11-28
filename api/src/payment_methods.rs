//! Saved payment methods (PLAN 51, 52, 55; SECURITY S1/S9/S21).
//!
//! Stripe holds every credential (PCI SAQ A). `payment_methods` keeps only the Stripe ids plus what a
//! person needs to recognise a method: type, brand, last4, expiry, bank name (BECS, derived from the BSB
//! prefix — the BSB itself is never stored). A method belongs to one owner: a retail customer or an
//! operator org (one Stripe Customer per org, shared by its members).
//!
//! **Agents never reach saved methods** (PLAN 55; agents pay with a Shared Payment Token). Every read or
//! use goes through an [`Owner`], which can only be built from a signed-in human [`Customer`] session or by
//! an admin, and [`assert_not_agent`] refuses any agent audit context.

use serde::Serialize;
use serde_json::{json, Value};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    audit::{self, AuditCtx},
    auth::Customer,
    email::{self, Email},
    error::{AppError, AppResult},
    orders::html_escape,
    state::AppState,
    stripe::{self, kv, Form},
};

/// Whose methods. Constructed only from a human session (customer / org member) or by admin handlers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Customer(Uuid),
    Org(Uuid),
}

impl Owner {
    pub fn retail(c: &Customer) -> Self {
        Owner::Customer(c.id)
    }
    /// Caller has already proven `c` is a member of `org` (`routes::payment_methods::membership`).
    pub fn org(org: Uuid) -> Self {
        Owner::Org(org)
    }
    fn ids(self) -> (Option<Uuid>, Option<Uuid>) {
        match self {
            Owner::Customer(id) => (Some(id), None),
            Owner::Org(id) => (None, Some(id)),
        }
    }
    fn label(self) -> &'static str {
        match self {
            Owner::Customer(_) => "customer",
            Owner::Org(_) => "org",
        }
    }
}

/// PLAN 55: saved methods are for people, never agents. Called on every list/use/add/remove path.
pub fn assert_not_agent(ctx: &AuditCtx) -> AppResult<()> {
    debug_assert_ne!(ctx.actor_type, "agent", "agent context reached saved payment methods");
    if ctx.actor_type == "agent" {
        tracing::error!("agent context tried to reach saved payment methods");
        return Err(AppError::Forbidden);
    }
    Ok(())
}

/// What the UI shows. Never a PAN / BSB / account number (we never have them).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MethodView {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub kind: String,
    pub brand: Option<String>,
    pub last4: Option<String>,
    pub exp_month: Option<i32>,
    pub exp_year: Option<i32>,
    pub bank_name: Option<String>,
    pub is_default: bool,
    pub mandate_failed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub mandate_failure: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// Card expired / expiring within 30 days (computed in SQL).
    pub expiring: bool,
    pub expired: bool,
}

const VIEW_COLS: &str = "id, type AS kind, brand, last4, exp_month, exp_year, bank_name, is_default, mandate_failed_at, mandate_failure, created_at,
    (exp_year IS NOT NULL AND (make_date(exp_year, exp_month, 1) + interval '1 month') <= (now() + interval '30 days')) AS expiring,
    (exp_year IS NOT NULL AND (make_date(exp_year, exp_month, 1) + interval '1 month') <= now()) AS expired";

pub async fn list(db: &PgPool, owner: Owner) -> AppResult<Vec<MethodView>> {
    let (c, o) = owner.ids();
    Ok(sqlx::query_as(&format!(
        "SELECT {VIEW_COLS} FROM payment_methods WHERE ($1::uuid IS NOT NULL AND customer_id = $1) OR ($2::uuid IS NOT NULL AND org_id = $2)
         ORDER BY is_default DESC, created_at DESC"
    ))
    .bind(c)
    .bind(o)
    .fetch_all(db)
    .await?)
}

/// One method, only if `owner` holds it (S9: everything scoped by owner — a foreign id is a 404).
pub async fn owned(conn: &mut PgConnection, owner: Owner, id: Uuid, lock: bool) -> AppResult<(MethodView, String, String)> {
    let (c, o) = owner.ids();
    let row: Option<(Uuid, String, Option<String>, Option<String>, Option<i32>, Option<i32>, Option<String>, bool, Option<chrono::DateTime<chrono::Utc>>, Option<String>, chrono::DateTime<chrono::Utc>, bool, bool, String, String)> =
        sqlx::query_as(&format!(
            "SELECT {VIEW_COLS}, stripe_pm, stripe_customer FROM payment_methods
             WHERE id = $3 AND (($1::uuid IS NOT NULL AND customer_id = $1) OR ($2::uuid IS NOT NULL AND org_id = $2)){}",
            if lock { " FOR UPDATE" } else { "" }
        ))
        .bind(c)
        .bind(o)
        .bind(id)
        .fetch_optional(conn)
        .await?;
    let r = row.ok_or(AppError::NotFound)?;
    let view = MethodView {
        id: r.0, kind: r.1, brand: r.2, last4: r.3, exp_month: r.4, exp_year: r.5, bank_name: r.6, is_default: r.7,
        mandate_failed_at: r.8, mandate_failure: r.9, created_at: r.10, expiring: r.11, expired: r.12,
    };
    Ok((view, r.13, r.14))
}

/// Short human label for audit/email: "Visa •••• 4242", "ANZ Bank •••• 6789".
pub fn label(m: &MethodView) -> String {
    let name = match m.kind.as_str() {
        "au_becs_debit" => m.bank_name.clone().unwrap_or_else(|| "Bank Account".into()),
        "link" => "Link".into(),
        _ => m.brand.as_deref().map(title_brand).unwrap_or_else(|| "Card".into()),
    };
    match &m.last4 {
        Some(l) => format!("{name} •••• {l}"),
        None => name,
    }
}

fn title_brand(b: &str) -> String {
    match b {
        "amex" => "Amex".into(),
        "mastercard" => "Mastercard".into(),
        "visa" => "Visa".into(),
        "eftpos_au" => "eftpos".into(),
        "diners" => "Diners".into(),
        "jcb" => "JCB".into(),
        "unionpay" => "UnionPay".into(),
        other => {
            let mut c = other.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

/// Bank from the BSB's first two digits (APCA). Only the name is kept, never the BSB.
pub fn bank_from_bsb(bsb: &str) -> Option<&'static str> {
    let p: String = bsb.chars().filter(char::is_ascii_digit).take(2).collect();
    Some(match p.as_str() {
        "01" => "ANZ",
        "03" | "73" => "Westpac",
        "06" | "76" => "CommBank",
        "08" | "30" => "NAB",
        "10" => "BankSA",
        "11" => "St.George",
        "12" => "Bank of Queensland",
        "18" => "Macquarie",
        "48" => "Suncorp",
        "63" => "Bendigo Bank",
        "92" => "ING",
        "80" => "Cuscal",
        _ => return None,
    })
}

/// Display facts from a Stripe PaymentMethod object. `None` = not a reusable type we keep.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub kind: &'static str,
    pub brand: Option<String>,
    pub last4: Option<String>,
    pub exp_month: Option<i32>,
    pub exp_year: Option<i32>,
    pub bank_name: Option<String>,
}

pub fn facts(pm: &Value) -> Option<Facts> {
    let s = |v: &Value| v.as_str().map(str::to_string);
    let i = |v: &Value| v.as_i64().map(|n| n as i32);
    match pm["type"].as_str()? {
        "card" => Some(Facts {
            kind: "card",
            brand: s(&pm["card"]["display_brand"]).or_else(|| s(&pm["card"]["brand"])),
            last4: s(&pm["card"]["last4"]),
            exp_month: i(&pm["card"]["exp_month"]),
            exp_year: i(&pm["card"]["exp_year"]),
            bank_name: None,
        }),
        "au_becs_debit" => Some(Facts {
            kind: "au_becs_debit",
            brand: None,
            last4: s(&pm["au_becs_debit"]["last4"]),
            exp_month: None,
            exp_year: None,
            bank_name: Some(pm["au_becs_debit"]["bsb_number"].as_str().and_then(bank_from_bsb).unwrap_or("Bank Account").to_string()),
        }),
        "link" => Some(Facts { kind: "link", brand: Some("link".into()), last4: None, exp_month: None, exp_year: None, bank_name: None }),
        _ => None,
    }
}

/// Retail keeps card + Link; operator orgs keep card + BECS Direct Debit (PLAN 51/52).
fn allowed(owner: Owner, kind: &str) -> bool {
    match owner {
        Owner::Customer(_) => matches!(kind, "card" | "link"),
        Owner::Org(_) => matches!(kind, "card" | "au_becs_debit"),
    }
}

/// Lazily create the Stripe Customer for a retail customer or an org and remember it. Keyed so a retry
/// (or two racing requests) returns the same Stripe object; the DB keeps the first one written.
pub async fn ensure_stripe_customer(st: &AppState, owner: Owner) -> AppResult<String> {
    let (table, email_col, id, key) = match owner {
        Owner::Customer(id) => ("customers", "email", id, format!("cust-customer-{id}")),
        // Same key the invoice path uses, so both converge on one Stripe Customer per org.
        Owner::Org(id) => ("orgs", "contact_email", id, format!("org-customer-{id}")),
    };
    let (existing, email, name): (Option<String>, String, Option<String>) =
        sqlx::query_as(&format!("SELECT stripe_customer, {email_col}, name FROM {table} WHERE id = $1")).bind(id).fetch_one(&st.db).await?;
    if let Some(sc) = existing {
        return Ok(sc);
    }
    let mut f: Form = vec![];
    kv(&mut f, "email", &email);
    if let Some(n) = name.as_deref().filter(|n| !n.trim().is_empty()) {
        kv(&mut f, "name", n);
    }
    kv(&mut f, format!("metadata[{}_id]", owner.label()), id);
    let c = stripe::post(st, "/customers", &f, Some(&key)).await?;
    let sc = c["id"].as_str().filter(|s| s.starts_with("cus_")).ok_or_else(|| anyhow::anyhow!("stripe: no customer id"))?.to_string();
    // First writer wins; a racing request reads back the stored id.
    let (stored,): (Option<String>,) = sqlx::query_as(&format!(
        "UPDATE {table} SET stripe_customer = COALESCE(stripe_customer, $2) WHERE id = $1 RETURNING stripe_customer"
    ))
    .bind(id)
    .bind(&sc)
    .fetch_one(&st.db)
    .await?;
    Ok(stored.unwrap_or(sc))
}

/// Retail Embedded Checkout for a signed-in shopper: attach their Stripe Customer, show their saved
/// methods, and offer Stripe's own "Save for next time" checkbox (opt-in → `setup_future_usage`).
/// Guests keep `customer_email`-less sessions with Link (unchanged).
pub async fn checkout_fields(st: &AppState, c: &Customer, f: &mut Form) -> AppResult<()> {
    let sc = ensure_stripe_customer(st, Owner::retail(c)).await?;
    kv(f, "customer", sc);
    // Tax + shipping collection with an existing Customer: keep its address in sync.
    kv(f, "customer_update[address]", "auto");
    kv(f, "customer_update[shipping]", "auto");
    kv(f, "saved_payment_method_options[payment_method_save]", "enabled");
    kv(f, "saved_payment_method_options[allow_redisplay_filters][0]", "always");
    Ok(())
}

/// Owner for a Stripe Customer id (webhooks only know `cus_…`).
async fn owner_of(db: &PgPool, stripe_customer: &str) -> AppResult<Option<Owner>> {
    let row: Option<(String, Uuid)> = sqlx::query_as(
        "SELECT 'customer', id FROM customers WHERE stripe_customer = $1
         UNION ALL SELECT 'org', id FROM orgs WHERE stripe_customer = $1 LIMIT 1",
    )
    .bind(stripe_customer)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(k, id)| if k == "org" { Owner::Org(id) } else { Owner::Customer(id) }))
}

/// Insert or refresh a method from a Stripe PaymentMethod object. Idempotent (webhook + client sync
/// both call it). A new row is audited in the same tx; a new org method emails the org admins.
/// Returns the row id when the method belongs to a known owner.
pub async fn upsert(st: &AppState, pm: &Value, ctx: &AuditCtx, added_by: Option<Uuid>) -> AppResult<Option<Uuid>> {
    assert_not_agent(ctx)?;
    let (Some(pm_id), Some(sc)) = (pm["id"].as_str(), pm["customer"].as_str()) else { return Ok(None) };
    let Some(f) = facts(pm) else { return Ok(None) };
    let Some(owner) = owner_of(&st.db, sc).await? else { return Ok(None) };
    if !allowed(owner, f.kind) {
        return Ok(None);
    }
    let (c, o) = owner.ids();
    let mut tx = st.db.begin().await?;
    // Serialise per owner so the "first method becomes default" rule can't race.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 51))")
        .bind(c.or(o).map(|u| u.to_string()))
        .execute(&mut *tx)
        .await?;
    let row: Option<(Uuid, bool)> = sqlx::query_as(
        "INSERT INTO payment_methods (customer_id, org_id, stripe_pm, stripe_customer, type, brand, last4, exp_month, exp_year, bank_name, is_default, added_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10,
                 NOT EXISTS (SELECT 1 FROM payment_methods WHERE customer_id = $1 OR org_id = $2), $11)
         ON CONFLICT (stripe_pm) DO UPDATE SET brand = EXCLUDED.brand, last4 = EXCLUDED.last4, exp_month = EXCLUDED.exp_month,
             exp_year = EXCLUDED.exp_year, bank_name = EXCLUDED.bank_name
           WHERE payment_methods.stripe_customer = EXCLUDED.stripe_customer
         RETURNING id, (xmax = 0)",
    )
    .bind(c)
    .bind(o)
    .bind(pm_id)
    .bind(sc)
    .bind(f.kind)
    .bind(&f.brand)
    .bind(&f.last4)
    .bind(f.exp_month)
    .bind(f.exp_year)
    .bind(&f.bank_name)
    .bind(added_by)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((id, fresh)) = row else {
        tx.rollback().await?;
        return Ok(None);
    };
    let mut view = None;
    if fresh {
        let (v, _, _) = owned(&mut tx, owner, id, false).await?;
        audit::record(&mut tx, ctx, "payment_method.add", owner.label(), Some(c.or(o).unwrap_or_default().to_string()), None,
            Some(json!({"payment_method_id": id, "type": v.kind, "label": label(&v)}))).await?;
        view = Some(v);
    }
    tx.commit().await?;
    if let (Some(v), Owner::Org(org)) = (view, owner) {
        notify_org(st, org, "added", &label(&v), ctx.actor_email.as_deref()).await;
    }
    Ok(Some(id))
}

pub async fn set_default(st: &AppState, owner: Owner, id: Uuid, ctx: &AuditCtx) -> AppResult<()> {
    assert_not_agent(ctx)?;
    let (c, o) = owner.ids();
    let mut tx = st.db.begin().await?;
    let (v, _, _) = owned(&mut tx, owner, id, true).await?;
    sqlx::query("UPDATE payment_methods SET is_default = false WHERE is_default AND (customer_id = $1 OR org_id = $2)")
        .bind(c)
        .bind(o)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE payment_methods SET is_default = true WHERE id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, ctx, "payment_method.default", owner.label(), Some(c.or(o).unwrap_or_default().to_string()), None,
        Some(json!({"payment_method_id": id, "label": label(&v)}))).await?;
    tx.commit().await?;
    Ok(())
}

/// Detach in Stripe, then delete our row (audited). A method Stripe already forgot is still removed here.
pub async fn remove(st: &AppState, owner: Owner, id: Uuid, ctx: &AuditCtx) -> AppResult<()> {
    assert_not_agent(ctx)?;
    let (v, pm, _) = {
        let mut conn = st.db.acquire().await?;
        owned(&mut conn, owner, id, false).await?
    };
    if st.cfg.stripe_secret.is_some() {
        match stripe::post(st, &format!("/payment_methods/{}/detach", safe_id(&pm)?), &vec![], None).await {
            Ok(_) => {}
            Err(AppError::Unprocessable(_, msg)) if msg.contains("not attached") || msg.contains("No such") => {}
            Err(e) => return Err(e),
        }
    }
    detach_local(st, owner, id, &v, ctx).await?;
    if let Owner::Org(org) = owner {
        notify_org(st, org, "removed", &label(&v), ctx.actor_email.as_deref()).await;
    }
    Ok(())
}

async fn detach_local(st: &AppState, owner: Owner, id: Uuid, v: &MethodView, ctx: &AuditCtx) -> AppResult<()> {
    let (c, o) = owner.ids();
    let mut tx = st.db.begin().await?;
    let gone = sqlx::query("DELETE FROM payment_methods WHERE id = $1").bind(id).execute(&mut *tx).await?.rows_affected();
    if gone == 0 {
        return Ok(());
    }
    if v.is_default {
        // Newest remaining method takes over as default.
        sqlx::query(
            "UPDATE payment_methods SET is_default = true WHERE id = (
               SELECT id FROM payment_methods WHERE customer_id = $1 OR org_id = $2 ORDER BY created_at DESC LIMIT 1)",
        )
        .bind(c)
        .bind(o)
        .execute(&mut *tx)
        .await?;
    }
    audit::record(&mut tx, ctx, "payment_method.remove", owner.label(), Some(c.or(o).unwrap_or_default().to_string()),
        Some(json!({"payment_method_id": id, "type": v.kind, "label": label(v)})), None).await?;
    tx.commit().await?;
    Ok(())
}

/// Stripe ids interpolated into paths: id charset only (no `/`, `..`, `?`).
pub fn safe_id(id: &str) -> AppResult<&str> {
    if !id.is_empty() && id.len() <= 255 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        Ok(id)
    } else {
        Err(AppError::NotFound)
    }
}

/// PLAN 55: org admins hear about every method added or removed (fire-and-forget; failure is logged).
pub async fn notify_org(st: &AppState, org: Uuid, verb: &str, what: &str, by: Option<&str>) {
    let rows: Result<Vec<(String, String)>, _> = sqlx::query_as(
        "SELECT c.email, o.name FROM org_members m JOIN customers c ON c.id = m.customer_id JOIN orgs o ON o.id = m.org_id
         WHERE m.org_id = $1 AND m.role = 'org_admin' AND c.email_suppressed_at IS NULL",
    )
    .bind(org)
    .fetch_all(&st.db)
    .await;
    let rows = match rows {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, "payment method notice: lookup failed");
            return;
        }
    };
    let by = by.map(|b| format!(" by {b}")).unwrap_or_default();
    for (to, org_name) in rows {
        let heading = if verb == "added" { "Payment Method Added" } else { "Payment Method Removed" };
        let inner = format!(
            "<h1 style=\"font-family:Poppins,Arial;text-transform:uppercase;font-size:22px\">{heading}</h1>
             <p><strong>{}</strong> was {verb} on the {} operator account{}.</p>
             <p>If you didn't expect this, remove it from your operator portal and reply to this email.</p>
             <p><a href=\"{}/account/operator\" style=\"color:#0a0a0a\">Open Operator Portal</a></p>",
            html_escape(what),
            html_escape(&org_name),
            html_escape(&by),
            st.cfg.site_url
        );
        let subject = format!("{heading}: {what}");
        let text = format!("{what} was {verb} on the {org_name} operator account{by}.");
        if let Err(e) = st
            .mailer
            .send(Email { to: &to, subject: &subject, html: &email::layout(heading, &inner, ""), text: &text, unsubscribe: None })
            .await
        {
            tracing::warn!(error = %e, "payment method notice email failed");
        }
    }
}

/// Webhook events this module owns.
pub fn handles(kind: &str) -> bool {
    matches!(
        kind,
        "payment_method.attached" | "payment_method.detached" | "payment_method.updated" | "payment_method.automatically_updated"
            | "setup_intent.succeeded" | "mandate.updated"
    )
}

pub async fn webhook(st: &AppState, kind: &str, obj: &Value) -> AppResult<()> {
    let ctx = AuditCtx::system();
    match kind {
        "payment_method.attached" | "payment_method.updated" | "payment_method.automatically_updated" => {
            upsert(st, obj, &ctx, None).await?;
        }
        "setup_intent.succeeded" => {
            // Payment method may be an id or expanded.
            let pm = match &obj["payment_method"] {
                Value::String(id) => stripe::get(st, &format!("/payment_methods/{}", safe_id(id)?)).await?,
                v if v.is_object() => v.clone(),
                _ => return Ok(()),
            };
            upsert(st, &pm, &ctx, None).await?;
        }
        "payment_method.detached" => {
            let Some(pm) = obj["id"].as_str() else { return Ok(()) };
            let row: Option<(Uuid, Option<Uuid>, Option<Uuid>)> =
                sqlx::query_as("SELECT id, customer_id, org_id FROM payment_methods WHERE stripe_pm = $1").bind(pm).fetch_optional(&st.db).await?;
            if let Some((id, c, o)) = row {
                let owner = c.map(Owner::Customer).or(o.map(Owner::Org)).ok_or_else(|| anyhow::anyhow!("orphan method"))?;
                let (v, _, _) = owned(&mut *st.db.acquire().await?, owner, id, false).await?;
                detach_local(st, owner, id, &v, &ctx).await?;
                if let Owner::Org(org) = owner {
                    notify_org(st, org, "removed", &label(&v), None).await;
                }
            }
        }
        "mandate.updated" => {
            let inactive = obj["status"].as_str() == Some("inactive");
            if let (true, Some(pm)) = (inactive, obj["payment_method"].as_str()) {
                mandate_failed(&st.db, pm, "Direct debit mandate is no longer active").await?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// BECS debit failed / mandate went inactive → High To-Do for the team (PLAN 55).
pub async fn mandate_failed(db: &PgPool, stripe_pm: &str, reason: &str) -> AppResult<()> {
    let reason: String = reason.chars().take(200).collect();
    let mut tx = db.begin().await?;
    let hit: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "UPDATE payment_methods SET mandate_failed_at = now(), mandate_failure = $2
         WHERE stripe_pm = $1 AND type = 'au_becs_debit' RETURNING id, org_id",
    )
    .bind(stripe_pm)
    .bind(&reason)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((id, org)) = hit {
        audit::record(&mut tx, &AuditCtx::system(), "payment_method.mandate_failed", "org", org.map(|o| o.to_string()), None,
            Some(json!({"payment_method_id": id, "reason": reason}))).await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_never_keep_bank_numbers() {
        let pm = json!({"id": "pm_1", "type": "au_becs_debit", "customer": "cus_1",
            "au_becs_debit": {"bsb_number": "012345", "last4": "6789", "fingerprint": "x"}});
        let f = facts(&pm).unwrap();
        assert_eq!((f.kind, f.last4.as_deref(), f.bank_name.as_deref()), ("au_becs_debit", Some("6789"), Some("ANZ")));
        let dbg = format!("{f:?}");
        assert!(!dbg.contains("012345"), "BSB must not be kept");
        let card = json!({"type": "card", "card": {"brand": "visa", "last4": "4242", "exp_month": 4, "exp_year": 2030}});
        let f = facts(&card).unwrap();
        assert_eq!((f.brand.as_deref(), f.exp_month, f.exp_year), (Some("visa"), Some(4), Some(2030)));
        assert!(facts(&json!({"type": "afterpay_clearpay"})).is_none());
    }

    #[test]
    fn owner_type_rules() {
        let c = Owner::Customer(Uuid::nil());
        let o = Owner::Org(Uuid::nil());
        assert!(allowed(c, "card") && allowed(c, "link") && !allowed(c, "au_becs_debit"));
        assert!(allowed(o, "card") && allowed(o, "au_becs_debit") && !allowed(o, "link"));
    }

    #[test]
    fn agents_are_refused() {
        let agent = AuditCtx { actor_type: "agent", actor_id: None, actor_email: None, ip: None, user_agent: None };
        // debug_assert fires in tests; check the release-path branch through catch_unwind.
        let r = std::panic::catch_unwind(|| assert_not_agent(&agent));
        assert!(r.is_err() || r.unwrap().is_err());
        assert!(assert_not_agent(&AuditCtx::system()).is_ok());
    }

    #[test]
    fn labels_and_ids() {
        assert_eq!(bank_from_bsb("063-000"), Some("CommBank"));
        assert_eq!(bank_from_bsb("999999"), None);
        assert!(safe_id("pm_123abc").is_ok());
        assert!(safe_id("pm_1/../x").is_err());
    }
}
