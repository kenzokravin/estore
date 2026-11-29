//! Tier 1 — open checkout (PLAN 36). MCP `create_checkout` prices the items on the server (S1), then
//! creates a **hosted** Stripe Checkout Session and returns its URL with an itemised summary; a human
//! pays. The priced snapshot goes into `checkouts`, so the Stripe webhook / status poll turns the paid
//! session into an order exactly like a web checkout, tagged `channel=agentic`, `agent_tier=1`.
//! Each link is tracked in `agent_checkouts` (created → paid conversion = join on `stripe_session`).

use std::net::IpAddr;

use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::acp::{log_failure, resolve_items, AcpItem};
use crate::{
    audit::{self, AuditCtx},
    cart,
    error::AppError,
    money::{self, Money},
    orders::{NewItem, NewOrder},
    settings,
    state::AppState,
    stripe::{self, kv, Form},
};

pub const MAX_LINES: usize = 10;
pub const MAX_QTY: i32 = 10;
pub const MAX_UNITS: i32 = 20;
const LINK_HOURS: i64 = 24;

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct LinkItem {
    pub variant_id: Option<String>,
    pub sku: Option<String>,
    #[serde(alias = "quantity")]
    pub qty: i32,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct LinkArgs {
    pub items: Vec<LinkItem>,
    pub currency: Option<String>,
    pub email: Option<String>,
}

pub struct Caller {
    pub agent: String,
    pub session: Option<String>,
    pub ip: Option<IpAddr>,
    pub user_agent: Option<String>,
}

/// Tool failure the agent can still use: a message plus whatever we priced.
pub struct LinkError {
    pub message: String,
    pub quote: Option<Value>,
}

impl From<AppError> for LinkError {
    fn from(e: AppError) -> Self {
        let message = match &e {
            AppError::BadRequest(_, m) | AppError::Unprocessable(_, m) | AppError::Conflict(_, m) => m.clone(),
            AppError::TooMany => "Too many checkout links from this client — wait 10 minutes and try again".into(),
            other => {
                tracing::error!(error = %other, "create_checkout failed");
                "Something went wrong creating the checkout".into()
            }
        };
        Self { message, quote: None }
    }
}

/// Validate shape + caps; merge duplicate lines. Returns (key, qty) with key = variant id or SKU.
pub fn validate(items: &[LinkItem]) -> Result<Vec<(String, i32)>, String> {
    if items.is_empty() {
        return Err("items must contain at least one {sku or variant_id, qty}".into());
    }
    if items.len() > MAX_LINES {
        return Err(format!("At most {MAX_LINES} different items per checkout"));
    }
    let mut out: Vec<(String, i32)> = vec![];
    for (i, it) in items.iter().enumerate() {
        let key = match (it.variant_id.as_deref().map(str::trim), it.sku.as_deref().map(str::trim)) {
            (Some(v), _) if !v.is_empty() => v.to_string(),
            (_, Some(s)) if !s.is_empty() => s.to_string(),
            _ => return Err(format!("items[{i}] needs a sku or variant_id")),
        };
        if key.len() > 80 {
            return Err(format!("items[{i}] id is too long"));
        }
        if !(1..=MAX_QTY).contains(&it.qty) {
            return Err(format!("items[{i}].qty must be 1–{MAX_QTY}"));
        }
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 += it.qty,
            None => out.push((key, it.qty)),
        }
    }
    if out.iter().any(|(_, q)| *q > MAX_QTY) {
        return Err(format!("At most {MAX_QTY} of any one item per checkout"));
    }
    if out.iter().map(|(_, q)| q).sum::<i32>() > MAX_UNITS {
        return Err(format!("At most {MAX_UNITS} items in total per checkout"));
    }
    Ok(out)
}

fn label(options: &Value) -> String {
    options.as_object().map(|o| o.values().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" / ")).unwrap_or_default()
}

pub async fn create_checkout(st: &AppState, caller: &Caller, args: &Value) -> Result<Value, LinkError> {
    if crate::settings::pause(&st.db).await?.enabled {
        return Err(LinkError { message: "The store is paused right now — orders are closed. Please check back soon.".into(), quote: None });
    }
    let args: LinkArgs = serde_json::from_value(args.clone()).map_err(|e| LinkError {
        message: format!("Invalid arguments: {}", e.to_string().chars().take(160).collect::<String>()),
        quote: None,
    })?;
    let wanted = validate(&args.items).map_err(|m| LinkError { message: m, quote: None })?;
    let email = args.email.as_deref().map(str::trim).filter(|e| !e.is_empty());
    if email.is_some_and(|e| !crate::routes::subscribe::valid_email(e)) {
        return Err(LinkError { message: "email doesn't look valid (or omit it — the buyer enters it at checkout)".into(), quote: None });
    }
    if args.currency.as_deref().is_some_and(|c| !money::SUPPORTED.contains(&c.trim().to_ascii_uppercase().as_str())) {
        return Err(LinkError { message: format!("currency must be one of {}", money::SUPPORTED.join(", ")), quote: None });
    }
    let currency = money::normalize(args.currency.as_deref());

    // Per-IP + per-session limits (S13) — checked before any pricing work.
    st.limits.agent_link_ip.ip(caller.ip)?;
    let skey = caller.session.clone().unwrap_or_else(|| format!("ip:{}", caller.ip.map(|i| i.to_string()).unwrap_or_default()));
    if !st.limits.agent_link_session.check(&skey) {
        return Err(AppError::TooMany.into());
    }

    let req: Vec<AcpItem> = wanted.iter().map(|(k, q)| AcpItem { id: k.clone(), quantity: *q }).collect();
    let resolved = resolve_items(st, &req).await?;
    let unknown: Vec<&str> = wanted.iter().filter(|(k, _)| !resolved.iter().any(|r| &r.2 == k)).map(|(k, _)| k.as_str()).collect();
    if !unknown.is_empty() {
        return Err(LinkError { message: format!("Unknown or unavailable item(s): {} — use search_products / get_product for valid SKUs", unknown.join(", ")), quote: None });
    }
    let triples: Vec<(Uuid, Uuid, i32)> = resolved.iter().map(|(v, q, _)| (Uuid::new_v4(), *v, *q)).collect();
    let (priced, pricing) = cart::price_lines(&st.db, &triples, &currency, None).await?;
    let lines: Vec<cart::PricedLine> = priced.into_iter().map(|(_, l, _)| l).collect();
    if lines.len() < resolved.len() {
        return Err(LinkError { message: "One or more items are no longer available".into(), quote: None });
    }
    let short: Vec<String> = lines
        .iter()
        .filter(|l| l.qty > l.variant.stock)
        .map(|l| format!("{} {} — only {} in stock", l.title, label(&l.variant.options), l.variant.stock.max(0)))
        .collect();

    let ship = settings::shipping(&st.db).await?;
    let subtotal: i64 = lines.iter().map(|l| l.unit * l.qty as i64).sum();
    let subtotal_aud: i64 = lines.iter().map(|l| l.aud_unit * l.qty as i64).sum();
    let free = subtotal_aud >= ship.free_threshold;
    let std_amt = if free { 0 } else { pricing.fx.convert(ship.standard, &currency) };
    let exp_amt = pricing.fx.convert(ship.express, &currency);
    let total = subtotal + std_amt;
    let m = |a: i64| Money::new(a, &currency);

    let line_json: Vec<Value> = lines
        .iter()
        .map(|l| json!({
            "sku": l.variant.sku, "variant_id": l.variant.id, "title": l.title, "options": l.variant.options,
            "qty": l.qty, "unit": m(l.unit), "line": m(l.unit * l.qty as i64), "on_sale": l.sale.is_some(),
        }))
        .collect();
    let shipping_note = if free {
        format!("Standard shipping free (orders over {}); Express {} — chosen at checkout", money::format(pricing.fx.convert_raw(ship.free_threshold, &currency), &currency), m(exp_amt).formatted)
    } else {
        format!("Standard {} or Express {} — chosen at checkout; Australian addresses only", m(std_amt).formatted, m(exp_amt).formatted)
    };
    let mut summary_lines: Vec<String> = lines
        .iter()
        .map(|l| {
            let o = label(&l.variant.options);
            format!("{} × {}{} — {}", l.qty, l.title, if o.is_empty() { String::new() } else { format!(" ({o})") }, m(l.unit * l.qty as i64).formatted)
        })
        .collect();
    summary_lines.push(format!("Subtotal {}", m(subtotal).formatted));
    summary_lines.push(shipping_note.clone());
    summary_lines.push(format!("Total {} {currency} incl. GST (with Standard shipping)", m(total).formatted));
    let quote = json!({
        "currency": currency, "lines": line_json, "subtotal": m(subtotal),
        "shipping": {"standard": m(std_amt), "express": m(exp_amt), "free_standard": free, "note": shipping_note, "countries": ["AU"]},
        "total": m(total), "tax_note": "Prices include 10% GST",
    });
    if !short.is_empty() {
        return Err(LinkError { message: format!("Not enough stock: {}", short.join("; ")), quote: Some(quote) });
    }
    if let Err(msg) = money::stripe_amount(total, &currency) {
        return Err(LinkError { message: msg, quote: Some(quote) });
    }

    // Hosted Stripe Checkout (not embedded): the agent hands the URL to the buyer.
    let expires = chrono::Utc::now() + chrono::Duration::hours(LINK_HOURS) - chrono::Duration::minutes(1);
    let cur_l = currency.to_ascii_lowercase();
    let mut f: Form = vec![];
    kv(&mut f, "mode", "payment");
    kv(&mut f, "success_url", format!("{}/checkout/complete?session_id={{CHECKOUT_SESSION_ID}}", st.cfg.site_url));
    kv(&mut f, "cancel_url", format!("{}/shop", st.cfg.site_url));
    kv(&mut f, "expires_at", expires.timestamp());
    kv(&mut f, "automatic_tax[enabled]", "true");
    kv(&mut f, "shipping_address_collection[allowed_countries][0]", "AU");
    kv(&mut f, "phone_number_collection[enabled]", "true");
    kv(&mut f, "billing_address_collection", "auto");
    kv(&mut f, "customer_creation", "always");
    if let Some(e) = email {
        kv(&mut f, "customer_email", e);
    }
    for (i, l) in lines.iter().enumerate() {
        let p = format!("line_items[{i}]");
        kv(&mut f, format!("{p}[quantity]"), l.qty);
        kv(&mut f, format!("{p}[price_data][currency]"), &cur_l);
        kv(&mut f, format!("{p}[price_data][unit_amount]"), l.unit);
        kv(&mut f, format!("{p}[price_data][tax_behavior]"), "inclusive");
        kv(&mut f, format!("{p}[price_data][product_data][name]"), &l.title);
        let o = label(&l.variant.options);
        if !o.is_empty() {
            kv(&mut f, format!("{p}[price_data][product_data][description]"), o);
        }
        kv(&mut f, format!("{p}[price_data][product_data][metadata][variant_id]"), l.variant.id);
        kv(&mut f, format!("{p}[price_data][product_data][metadata][sku]"), &l.variant.sku);
    }
    for (i, (name, amt, min, max)) in [("Standard (AusPost)", std_amt, 2, 7), ("Express (AusPost)", exp_amt, 1, 3)].iter().enumerate() {
        let p = format!("shipping_options[{i}][shipping_rate_data]");
        kv(&mut f, format!("{p}[type]"), "fixed_amount");
        kv(&mut f, format!("{p}[display_name]"), name);
        kv(&mut f, format!("{p}[fixed_amount][amount]"), amt);
        kv(&mut f, format!("{p}[fixed_amount][currency]"), &cur_l);
        kv(&mut f, format!("{p}[tax_behavior]"), "inclusive");
        kv(&mut f, format!("{p}[delivery_estimate][minimum][unit]"), "business_day");
        kv(&mut f, format!("{p}[delivery_estimate][minimum][value]"), min);
        kv(&mut f, format!("{p}[delivery_estimate][maximum][unit]"), "business_day");
        kv(&mut f, format!("{p}[delivery_estimate][maximum][value]"), max);
    }
    kv(&mut f, "metadata[channel]", "agentic");
    kv(&mut f, "metadata[agent_tier]", 1);
    kv(&mut f, "metadata[agent_name]", &caller.agent);

    let items_rec = json!(lines.iter().map(|l| json!({"variant_id": l.variant.id, "sku": l.variant.sku, "qty": l.qty, "unit": l.unit})).collect::<Vec<_>>());
    let total_aud = pricing.fx.to_aud(total, &currency);
    let ip = caller.ip.map(|i| i.to_string());
    let session = match stripe::post(st, "/checkout/sessions", &f, None).await {
        Ok(s) => s,
        Err(e) => {
            let (code, message) = match &e {
                AppError::Unprocessable("payments_unavailable", _) => ("payments_unavailable", "Online checkout links aren't available right now — the buyer can order at the shop URL instead".to_string()),
                _ => ("stripe_error", "Couldn't create the checkout link — try again shortly".to_string()),
            };
            tracing::warn!(error = %e, "tier-1 checkout link failed");
            let rec: Result<(Uuid,), _> = sqlx::query_as(
                "INSERT INTO agent_checkouts (agent_name, mcp_session, ip_net, currency, total, total_aud, items, status, error)
                 VALUES ($1,$2, CASE WHEN $3::inet IS NULL THEN NULL ELSE network(set_masklen($3::inet, CASE WHEN family($3::inet) = 4 THEN 24 ELSE 48 END)) END,
                         $4,$5,$6,$7,'failed',$8) RETURNING id",
            )
            .bind(&caller.agent)
            .bind(&caller.session)
            .bind(&ip)
            .bind(&currency)
            .bind(total)
            .bind(total_aud)
            .bind(&items_rec)
            .bind(code)
            .fetch_one(&st.db)
            .await;
            let reference = rec.map(|r| r.0.to_string()).unwrap_or_default();
            log_failure(st, 1, None, Some(&caller.agent), code, &reference).await;
            return Err(LinkError { message, quote: Some(quote) });
        }
    };
    let sid = session["id"].as_str().unwrap_or_default().to_string();
    let url = session["url"].as_str().unwrap_or_default().to_string();
    if sid.is_empty() || url.is_empty() {
        return Err(AppError::Other(anyhow::anyhow!("stripe: checkout session without id/url")).into());
    }

    let snap = NewOrder {
        email: email.unwrap_or_default().to_string(),
        currency: currency.clone(),
        subtotal,
        channel: "agentic".into(),
        source: Some(caller.agent.clone()),
        ip: ip.clone(),
        agent_tier: Some(1),
        agent_name: Some(caller.agent.clone()),
        items: lines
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
    let mut tx = st.db.begin().await.map_err(AppError::from)?;
    sqlx::query("INSERT INTO checkouts (stripe_session, cart_id, snapshot) VALUES ($1, NULL, $2)")
        .bind(&sid)
        .bind(serde_json::to_value(&snap).map_err(anyhow::Error::from).map_err(AppError::from)?)
        .execute(&mut *tx)
        .await
        .map_err(AppError::from)?;
    let (link_id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO agent_checkouts (stripe_session, agent_name, mcp_session, ip_net, currency, total, total_aud, items, expires_at)
         VALUES ($1,$2,$3, CASE WHEN $4::inet IS NULL THEN NULL ELSE network(set_masklen($4::inet, CASE WHEN family($4::inet) = 4 THEN 24 ELSE 48 END)) END,
                 $5,$6,$7,$8,$9) RETURNING id",
    )
    .bind(&sid)
    .bind(&caller.agent)
    .bind(&caller.session)
    .bind(&ip)
    .bind(&currency)
    .bind(total)
    .bind(total_aud)
    .bind(&items_rec)
    .bind(expires)
    .fetch_one(&mut *tx)
    .await
    .map_err(AppError::from)?;
    let ctx = AuditCtx { actor_email: Some(format!("agent:{}", caller.agent)), ..agent_ctx(caller) };
    audit::record(&mut tx, &ctx, "agent.checkout_link", "agent_checkout", Some(link_id.to_string()), None,
        Some(json!({"tier": 1, "currency": currency, "total": total, "items": items_rec}))).await.map_err(AppError::from)?;
    tx.commit().await.map_err(AppError::from)?;

    summary_lines.push(format!("Pay here: {url}"));
    summary_lines.push(format!("Link expires {} UTC. Ships to Australian addresses only; 30-day returns.", expires.format("%-d %b %Y %H:%M")));
    let mut out = quote;
    out["checkout_url"] = json!(url);
    out["expires_at"] = json!(expires);
    out["checkout_id"] = json!(link_id);
    out["summary"] = json!(summary_lines.join("\n"));
    out["next_step"] = json!("Give checkout_url to the buyer. They enter their Australian shipping address and pay on Stripe's secure page; the order is confirmed by email.");
    Ok(out)
}

fn agent_ctx(c: &Caller) -> AuditCtx {
    AuditCtx::agent(&crate::auth::ClientInfo { ip: c.ip, user_agent: c.user_agent.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn it(sku: &str, qty: i32) -> LinkItem {
        LinkItem { variant_id: None, sku: Some(sku.into()), qty }
    }

    #[test]
    fn caps() {
        assert!(validate(&[]).is_err());
        assert_eq!(validate(&[it("A", 2), it("A", 3), it("B", 1)]).unwrap(), vec![("A".into(), 5), ("B".into(), 1)]);
        assert!(validate(&[it("A", 0)]).is_err());
        assert!(validate(&[it("A", 11)]).is_err());
        assert!(validate(&[it("A", 6), it("A", 6)]).is_err(), "merged line over the per-item cap");
        assert!(validate(&(0..11).map(|i| it(&format!("S{i}"), 1)).collect::<Vec<_>>()).is_err(), "too many lines");
        assert!(validate(&[it("A", 10), it("B", 10), it("C", 1)]).is_err(), "over 20 units");
        assert!(validate(&[LinkItem { variant_id: None, sku: None, qty: 1 }]).is_err());
        let v = LinkItem { variant_id: Some("00000000-0000-0000-0000-000000000001".into()), sku: Some("ignored".into()), qty: 1 };
        assert_eq!(validate(&[v]).unwrap()[0].0, "00000000-0000-0000-0000-000000000001");
    }
}
