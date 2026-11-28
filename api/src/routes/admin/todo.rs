//! Dashboard To-Do (FINANCE 31–34). Items are computed live from the tables that back them — one
//! `UNION ALL` query per role, cached 30 s, invalidated on dismiss/snooze/restore — so they resolve
//! themselves when the condition clears. Only Done/Snooze is stored (`todo_dismissals`).
//!
//! Adding a source = one `Source` entry: a static SQL branch returning
//! `(source, urgency, entity_type, entity_id, title, detail, issued_at, href)`.
//! Shared binds: `$1` = refund auto-approve limit (AUD cents), `$2` = caller is superadmin.

use std::{sync::LazyLock, time::Duration};

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    audit,
    auth::{AdminUser, SUPERADMIN},
    error::{AppError, AppResult},
    settings,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/todo", get(list))
        .route("/todo/{fingerprint}/dismiss", post(dismiss).delete(restore))
        .route("/todo/{fingerprint}/snooze", post(snooze))
        .route("/todo/dismiss-all", post(dismiss_all))
        .route("/todo/restore-all", post(restore_all))
}

/// Who can see a source. Finance-only sources (and ones whose fix lives on a superadmin page) are `Super`.
#[derive(Clone, Copy, PartialEq)]
enum Access {
    All,
    Super,
}

struct Source {
    key: &'static str,
    access: Access,
    sql: &'static str,
}

/// Per-branch cap so one noisy source can't drown the list.
const PER_SOURCE: i64 = 50;

macro_rules! money {
    ($e:literal) => {
        concat!("'$' || to_char((", $e, ")::numeric / 100, 'FM999,999,990.00')")
    };
}

const SOURCES: &[Source] = &[
    // ── critical ───────────────────────────────────────────────
    Source {
        key: "dispute_due",
        access: Access::Super,
        sql: concat!(
            "SELECT 'dispute_due', 'critical', 'dispute', d.id,
                'Dispute Evidence Due ' || to_char(d.evidence_due_by AT TIME ZONE 'Australia/Sydney', 'DD Mon HH24:MI'),
                concat_ws(' · ', 'Order #' || o.number, ", money!("COALESCE(d.amount_aud, d.amount)"), ", d.reason),
                d.created, '/admin/finance?tab=disputes'
             FROM disputes d LEFT JOIN orders o ON o.id = d.order_id
             WHERE d.status IN ('needs_response', 'warning_needs_response') AND d.evidence_due_by <= now() + interval '3 days'
             ORDER BY d.evidence_due_by"
        ),
    },
    Source {
        key: "order_flagged",
        access: Access::All,
        sql: "SELECT 'order_flagged', 'critical', 'order', o.id::text, 'Order #' || o.number || ' Needs Review',
                concat_ws(' · ', CASE WHEN o.radar_risk_level = 'highest' THEN 'Stripe Radar: highest risk' END,
                    CASE WHEN o.flag ~ 'amount_mismatch' THEN 'Amount paid doesn''t match the order' END,
                    CASE WHEN o.flag ~ 'discount_mismatch' THEN 'Discount doesn''t match the code' END,
                    'Held until reviewed'),
                o.created_at, '/admin/orders/' || o.id
             FROM orders o
             WHERE o.status IN ('paid', 'invoiced') AND o.created_at > now() - interval '90 days'
               AND (o.radar_risk_level = 'highest' OR (o.flag IS NOT NULL AND o.flag ~ '(amount|discount)_mismatch'))
             ORDER BY o.created_at",
    },
    Source {
        key: "webhook_failed",
        access: Access::Super,
        sql: "SELECT 'webhook_failed', 'critical', 'webhook', w.id::text, 'Webhook Failed: ' || w.type,
                initcap(w.provider) || ' · ' || left(w.error, 140), w.received_at, '/admin/webhooks?errors=true'
             FROM webhook_events w
             WHERE w.error IS NOT NULL AND w.processed_at IS NULL AND w.received_at > now() - interval '30 days'
             ORDER BY w.received_at",
    },
    Source {
        key: "invoice_stuck",
        access: Access::All,
        sql: concat!(
            "SELECT 'invoice_stuck', 'critical', 'order', o.id::text, 'Invoice Stuck On Order #' || o.number,
                'Pending for ' || floor(extract(epoch FROM now() - o.created_at) / 3600)::int || 'h · ' || ", money!("o.total_aud"), " || ' · stock is reserved',
                o.created_at, '/admin/orders/' || o.id
             FROM orders o WHERE o.status = 'pending_invoice' AND o.created_at < now() - interval '1 hour'
             ORDER BY o.created_at"
        ),
    },
    Source {
        key: "sale_loss",
        access: Access::All,
        sql: "SELECT 'sale_loss', 'critical', 'sale', s.id::text, s.name || ' Is Selling At A Loss',
                count(*) || ' variant' || CASE WHEN count(*) = 1 THEN '' ELSE 's' END || ' priced below landed cost + fees',
                COALESCE(s.starts_at, s.updated_at), '/admin/sales/' || s.id
             FROM sales s JOIN sale_variant_snapshot v ON v.sale_id = s.id AND v.flag = 'loss'
             WHERE s.status = 'live' GROUP BY s.id ORDER BY 7",
    },
    Source {
        // PLAN 38: ≥ 5 failed agent checkouts (either tier) in the last hour. One item per Sydney day.
        key: "agent_failure_spike",
        access: Access::Super,
        sql: "SELECT 'agent_failure_spike', 'critical', 'agents', to_char(now() AT TIME ZONE 'Australia/Sydney', 'YYYY-MM-DD'),
                'Agent Checkout Failures Spiking',
                count(*) || ' failed agent checkouts in the last hour · most common: ' || mode() WITHIN GROUP (ORDER BY f.code),
                min(f.at), '/admin/agents#problems'
             FROM agent_failures f WHERE f.at > now() - interval '1 hour'
             HAVING count(*) >= 5",
    },
    // ── high ───────────────────────────────────────────────────
    Source {
        key: "refund_pending",
        access: Access::All,
        sql: concat!(
            "SELECT 'refund_pending', 'high', 'refund', r.id::text,
                CASE WHEN r.return_id IS NOT NULL THEN 'Return Request' ELSE 'Refund Awaiting Approval' END || ' · Order #' || o.number,
                concat_ws(' · ', ", money!("r.amount_aud"), ", left(r.reason, 100),
                    CASE WHEN r.repeat_flag THEN 'Repeat refunder' END,
                    CASE WHEN r.amount_aud > $1 OR r.repeat_flag THEN 'Needs superadmin' END),
                r.created_at, '/admin/returns'
             FROM refund_requests r JOIN orders o ON o.id = r.order_id
             WHERE r.status = 'pending' AND ($2 OR (r.amount_aud <= $1 AND NOT r.repeat_flag))
             ORDER BY r.created_at"
        ),
    },
    Source {
        key: "unshipped",
        access: Access::All,
        sql: concat!(
            "SELECT 'unshipped', 'high', 'order', o.id::text, 'Order #' || o.number || ' Not Shipped',
                'Paid ' || to_char(o.created_at AT TIME ZONE 'Australia/Sydney', 'Dy DD Mon') || ' · ' || ", money!("o.total_aud"), " || ' · ' || o.email,
                o.created_at, '/admin/orders/' || o.id
             FROM orders o
             WHERE o.status = 'paid' AND o.created_at < now() - interval '2 days'
               AND (SELECT count(*) FROM generate_series((o.created_at AT TIME ZONE 'Australia/Sydney')::date + 1,
                                                        (now() AT TIME ZONE 'Australia/Sydney')::date, interval '1 day') g
                    WHERE extract(isodow FROM g) < 6) > 2
             ORDER BY o.created_at"
        ),
    },
    Source {
        key: "out_of_stock",
        access: Access::All,
        sql: "SELECT 'out_of_stock', 'high', 'variant', v.id::text,
                p.title || COALESCE(' — ' || (SELECT string_agg(e.value, ' / ') FROM jsonb_each_text(v.options) e), '') || ' Out Of Stock',
                v.sku || ' · on an active product', COALESCE((SELECT max(m.at) FROM stock_movements m WHERE m.variant_id = v.id), p.updated_at),
                '/admin/products/' || p.id
             FROM variants v JOIN products p ON p.id = v.product_id
             WHERE p.status = 'active' AND v.stock <= 0
             ORDER BY 7",
    },
    Source {
        key: "acp_released",
        access: Access::Super,
        sql: "SELECT 'acp_released', 'high', 'acp_session', COALESCE(l.entity_id, l.id::text), 'Agent Checkout Released After Stall',
                'Session ' || COALESCE(l.entity_id, '?') || ' was stuck in progress and went back to ready-for-payment',
                l.at, '/admin/audit?action=acp.session_released'
             FROM audit_log l WHERE l.action = 'acp.session_released' AND l.at > now() - interval '24 hours'
             ORDER BY l.at",
    },
    Source {
        // PLAN 55: an operator's BECS direct debit failed or its mandate went inactive.
        key: "becs_mandate_failed",
        access: Access::All,
        sql: "SELECT 'becs_mandate_failed', 'high', 'payment_method', pm.id::text, 'Direct Debit Failing: ' || g.name,
                concat_ws(' · ', COALESCE(pm.bank_name, 'Bank account') || ' •••• ' || COALESCE(pm.last4, '?'), left(pm.mandate_failure, 120),
                    'Ask the org admin to re-add their bank account or use a card'),
                pm.mandate_failed_at, '/admin/operators/' || g.id
             FROM payment_methods pm JOIN orgs g ON g.id = pm.org_id
             WHERE pm.type = 'au_becs_debit' AND pm.mandate_failed_at IS NOT NULL AND pm.mandate_failed_at > now() - interval '60 days'
             ORDER BY pm.mandate_failed_at",
    },
    // ── normal ─────────────────────────────────────────────────
    Source {
        // PLAN 55: operator card expired or expiring within 30 days (reorders would fail).
        key: "operator_card_expiring",
        access: Access::All,
        sql: "SELECT 'operator_card_expiring', 'normal', 'payment_method', pm.id::text,
                g.name || CASE WHEN e.ends <= now() THEN ': Card Expired' ELSE ': Card Expiring' END,
                initcap(COALESCE(pm.brand, 'card')) || ' •••• ' || COALESCE(pm.last4, '?') || ' · expires ' || lpad(pm.exp_month::text, 2, '0') || '/' || pm.exp_year
                    || CASE WHEN pm.is_default THEN ' · default method' ELSE '' END,
                e.ends - interval '30 days', '/admin/operators/' || g.id
             FROM payment_methods pm JOIN orgs g ON g.id = pm.org_id
             CROSS JOIN LATERAL (SELECT (make_date(pm.exp_year, pm.exp_month, 1) + interval '1 month')::timestamp AT TIME ZONE 'Australia/Sydney' AS ends) e
             WHERE pm.type = 'card' AND pm.exp_year IS NOT NULL AND g.status = 'approved'
               AND e.ends <= now() + interval '30 days' AND e.ends > now() - interval '90 days'
             ORDER BY 7",
    },
    Source {
        key: "low_stock",
        access: Access::All,
        sql: "SELECT 'low_stock', 'normal', 'variant', v.id::text,
                p.title || COALESCE(' — ' || (SELECT string_agg(e.value, ' / ') FROM jsonb_each_text(v.options) e), '') || ' Low On Stock',
                v.stock || ' left (alert at ' || v.low_stock_threshold || ') · ' || v.sku,
                COALESCE((SELECT max(m.at) FROM stock_movements m WHERE m.variant_id = v.id), p.updated_at), '/admin/products/' || p.id
             FROM variants v JOIN products p ON p.id = v.product_id
             WHERE p.status = 'active' AND v.stock > 0 AND v.stock <= v.low_stock_threshold
             ORDER BY 7",
    },
    Source {
        key: "operator_pending",
        access: Access::All,
        sql: "SELECT 'operator_pending', 'normal', 'org', g.id::text, 'Operator Application: ' || g.name,
                concat_ws(' · ', initcap(g.type), g.contact_email, 'ABN ' || g.abn), g.created_at, '/admin/operators/' || g.id
             FROM orgs g WHERE g.status = 'pending' ORDER BY g.created_at",
    },
    Source {
        key: "affiliate_pending",
        access: Access::All,
        sql: "SELECT 'affiliate_pending', 'normal', 'affiliate', f.id::text, 'Affiliate Application: ' || f.name,
                concat_ws(' · ', f.email, 'Code ' || f.code,
                    (SELECT string_agg(initcap(k), ', ') FROM jsonb_object_keys(f.socials - 'followers') k)),
                f.created_at, '/admin/affiliates/' || f.id
             FROM affiliates f WHERE f.status = 'pending' ORDER BY f.created_at",
    },
    Source {
        key: "contact_unanswered",
        access: Access::All,
        sql: "SELECT 'contact_unanswered', 'normal', 'contact_message', m.id::text,
                'Unanswered Message From ' || m.name,
                concat_ws(' · ', initcap(replace(m.topic, '_', ' ')), left(regexp_replace(m.message, '\\s+', ' ', 'g'), 120)),
                m.created_at, 'mailto:' || m.email || '?subject=' || replace(COALESCE('Re: ' || initcap(replace(m.topic, '_', ' ')), 'Re: Your message'), ' ', '%20')
             FROM contact_messages m WHERE NOT m.handled AND m.created_at < now() - interval '24 hours'
             ORDER BY m.created_at",
    },
    Source {
        key: "po_overdue",
        access: Access::All,
        sql: "SELECT 'po_overdue', 'normal', 'purchase_order', po.id::text, po.number || ' Is Overdue',
                s.name || ' · expected ' || to_char(po.expected_at, 'DD Mon') || ' · ' || initcap(po.status),
                po.expected_at::timestamp AT TIME ZONE 'Australia/Sydney', '/admin/inventory/po/' || po.id
             FROM purchase_orders po JOIN suppliers s ON s.id = po.supplier_id
             WHERE po.status IN ('ordered', 'partial') AND po.expected_at < (now() AT TIME ZONE 'Australia/Sydney')::date
             ORDER BY po.expected_at",
    },
    Source {
        key: "sale_ending",
        access: Access::All,
        sql: "SELECT 'sale_ending', 'normal', 'sale', s.id::text, s.name || ' Ends Soon',
                'Ends ' || to_char(s.ends_at AT TIME ZONE 'Australia/Sydney', 'Dy DD Mon HH24:MI'), s.ends_at - interval '24 hours',
                '/admin/sales/' || s.id
             FROM sales s WHERE s.status = 'live' AND s.ends_at > now() AND s.ends_at <= now() + interval '24 hours'
             ORDER BY s.ends_at",
    },
    Source {
        key: "affiliate_fraud",
        access: Access::All,
        sql: "SELECT 'affiliate_fraud', 'normal', 'affiliate', f.id::text, 'Affiliate Fraud Signal: ' || f.name,
                count(*) || ' self-referral attempt' || CASE WHEN count(*) = 1 THEN '' ELSE 's' END || ' blocked in 30 days · code ' || f.code,
                min(o.created_at), '/admin/affiliates/' || f.id
             FROM orders o JOIN affiliates f ON f.id = o.affiliate_id
             WHERE o.flag IS NOT NULL AND o.flag LIKE '%self_referral%' AND o.created_at > now() - interval '30 days'
             GROUP BY f.id ORDER BY 7",
    },
    Source {
        key: "agent_key_expiring",
        access: Access::Super,
        sql: "SELECT 'agent_key_expiring', 'normal', 'agent_platform', p.id::text, 'Agent Key Expiring: ' || p.name,
                'Expires ' || to_char(p.expires_at AT TIME ZONE 'Australia/Sydney', 'Dy DD Mon') || ' · extend it or rotate and send the platform a new key',
                p.expires_at - interval '14 days', '/admin/agents/platforms'
             FROM agent_platforms p
             WHERE p.status = 'active' AND p.expires_at IS NOT NULL AND p.expires_at <= now() + interval '14 days'
             ORDER BY p.expires_at",
    },
    Source {
        key: "agent_key_unused",
        access: Access::Super,
        sql: "SELECT 'agent_key_unused', 'normal', 'agent_platform', p.id::text, 'Agent Key Unused: ' || p.name,
                CASE WHEN p.last_used_at IS NULL THEN 'Never used since ' || to_char(p.created_at AT TIME ZONE 'Australia/Sydney', 'DD Mon YYYY')
                     ELSE 'Last used ' || to_char(p.last_used_at AT TIME ZONE 'Australia/Sydney', 'DD Mon YYYY') END || ' · revoke it if the platform is gone',
                COALESCE(p.last_used_at, p.created_at) + interval '30 days', '/admin/agents/platforms'
             FROM agent_platforms p
             WHERE p.status = 'active' AND COALESCE(p.last_used_at, p.created_at) < now() - interval '30 days'
             ORDER BY COALESCE(p.last_used_at, p.created_at)",
    },
    // ── low ────────────────────────────────────────────────────
    Source {
        key: "dead_stock",
        access: Access::All,
        sql: concat!(
            "SELECT 'dead_stock', 'low', 'inventory', to_char(now() AT TIME ZONE 'Australia/Sydney', 'YYYY-MM'),
                count(*) || ' Variant' || CASE WHEN count(*) = 1 THEN '' ELSE 's' END || ' With No Sales In 90 Days',
                ", money!("sum(GREATEST(v.stock, 0) * COALESCE(c.manual_cost_aud, c.avg_cost_aud, 0))"), " || ' of stock at cost tied up',
                now() - interval '90 days', '/admin/inventory?tab=dead'
             FROM variants v JOIN products p ON p.id = v.product_id LEFT JOIN variant_costs c ON c.variant_id = v.id
             WHERE p.status = 'active' AND v.stock > 0 AND p.created_at < now() - interval '90 days'
               AND NOT EXISTS (SELECT 1 FROM order_items oi JOIN orders o ON o.id = oi.order_id
                               WHERE oi.variant_id = v.id AND o.created_at > now() - interval '90 days'
                                 AND o.status NOT IN ('pending', 'pending_invoice', 'failed', 'cancelled'))
             HAVING count(*) > 0"
        ),
    },
    Source {
        key: "payout_unreconciled",
        access: Access::Super,
        sql: concat!(
            "SELECT 'payout_unreconciled', 'low', 'payout', p.id, 'Payout Not Reconciled',
                ", money!("p.amount"), " || ' · arrived ' || COALESCE(to_char(p.arrival_date, 'DD Mon'), '?') || ' · no balance transactions linked',
                p.created, '/admin/finance?tab=recon'
             FROM payouts p
             WHERE p.status = 'paid' AND p.created > now() - interval '90 days'
               AND NOT EXISTS (SELECT 1 FROM stripe_balance_txns t WHERE t.payout_id = p.id)
             ORDER BY p.created"
        ),
    },
    Source {
        key: "post_overdue",
        access: Access::All,
        sql: "SELECT 'post_overdue', 'low', 'post', p.id::text, 'Draft Past Its Publish Date: ' || p.title,
                'Set for ' || to_char(p.published_at AT TIME ZONE 'Australia/Sydney', 'DD Mon') || ' but still a draft',
                p.published_at, '/admin/journal/' || p.id
             FROM posts p WHERE p.status = 'draft' AND p.published_at IS NOT NULL AND p.published_at < now()
             ORDER BY p.published_at",
    },
    Source {
        key: "commissions_payable",
        access: Access::Super,
        sql: concat!(
            "SELECT 'commissions_payable', 'low', 'affiliate_payout', to_char(now() AT TIME ZONE 'Australia/Sydney', 'YYYY-MM'),
                'Affiliate Commissions Payable',
                ", money!("sum(c.amount)"), " || ' across ' || count(DISTINCT c.affiliate_id) || ' affiliate' || CASE WHEN count(DISTINCT c.affiliate_id) = 1 THEN '' ELSE 's' END,
                min(c.payable_at), '/admin/affiliates'
             FROM affiliate_commissions c WHERE c.status = 'payable'
             HAVING sum(c.amount) > 0"
        ),
    },
    Source {
        // Monthly aggregate: active products scoring under the Feed Quality threshold (agents::FEED_THRESHOLD).
        key: "feed_quality",
        access: Access::Super,
        sql: "SELECT 'feed_quality', 'low', 'feed', to_char(now() AT TIME ZONE 'Australia/Sydney', 'YYYY-MM'),
                'Agent Feed Quality Below 70',
                count(*) || ' active product' || CASE WHEN count(*) = 1 THEN '' ELSE 's' END || ' need images, specs, a size chart or a category · lowest: '
                    || (array_agg(q.title ORDER BY q.score))[1],
                date_trunc('month', now()), '/admin/agents/feed?filter=needs_work'
             FROM agent_feed_quality q WHERE q.status = 'active' AND q.score < 70
             HAVING count(*) > 0",
    },
];

const URGENCIES: [&str; 4] = ["critical", "high", "normal", "low"];

fn visible(src: &Source, is_super: bool) -> bool {
    src.access == Access::All || is_super
}

/// The whole query for one role (static fragments only, S8).
fn build_sql(is_super: bool) -> String {
    let branches: Vec<String> = SOURCES
        .iter()
        .filter(|s| visible(s, is_super))
        .map(|s| format!("(SELECT * FROM ({}) b LIMIT {PER_SOURCE})", s.sql))
        .collect();
    format!(
        "SELECT x.source, x.urgency, x.entity_type, x.entity_id, x.title, x.detail, x.issued_at, x.href,
                d.action, d.until, d.at, da.email
         FROM ({}) x(source, urgency, entity_type, entity_id, title, detail, issued_at, href)
         LEFT JOIN todo_dismissals d ON d.fingerprint = x.source || ':' || x.entity_id || ':' || x.urgency
         LEFT JOIN admins da ON da.id = d.admin_id",
        branches.join("\n UNION ALL ")
    )
}

type Row = (String, String, String, String, String, Option<String>, Option<DateTime<Utc>>, String, Option<String>, Option<DateTime<Utc>>, Option<DateTime<Utc>>, Option<String>);

static CACHE: LazyLock<moka::future::Cache<&'static str, Value>> =
    LazyLock::new(|| moka::future::Cache::builder().max_capacity(8).time_to_live(Duration::from_secs(30)).build());

async fn compute(st: &AppState, is_super: bool) -> AppResult<Value> {
    let fin = settings::finance(&st.db).await?;
    let mut tx = st.db.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '10s'").execute(&mut *tx).await?;
    let rows: Vec<Row> = sqlx::query_as(&build_sql(is_super))
        .bind(fin.refund_auto_approve_max_aud)
        .bind(is_super)
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;
    let now = Utc::now();
    let mut items: Vec<(usize, Option<DateTime<Utc>>, Value)> = rows
        .into_iter()
        .map(|r| {
            let rank = URGENCIES.iter().position(|u| *u == r.1).unwrap_or(3);
            let fingerprint = format!("{}:{}:{}", r.0, r.3, r.1);
            let cleared = match (r.8.as_deref(), r.9) {
                (Some("dismiss"), _) => Some(json!({"action": "dismiss", "until": null, "at": r.10, "by": r.11})),
                (Some("snooze"), Some(until)) if until > now => Some(json!({"action": "snooze", "until": until, "at": r.10, "by": r.11})),
                _ => None,
            };
            let v = json!({
                "fingerprint": fingerprint, "urgency": r.1, "source": r.0, "title": r.4, "detail": r.5.unwrap_or_default(),
                "issued_at": r.6, "href": r.7, "entity_type": r.2, "entity_id": r.3, "cleared": cleared,
            });
            (rank, r.6, v)
        })
        .collect();
    // Urgency → oldest issue first.
    items.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut counts = json!({"critical": 0, "high": 0, "normal": 0, "low": 0});
    let mut cleared = 0;
    for (rank, _, v) in &items {
        if v["cleared"].is_null() {
            counts[URGENCIES[*rank]] = json!(counts[URGENCIES[*rank]].as_i64().unwrap_or(0) + 1);
        } else {
            cleared += 1;
        }
    }
    Ok(json!({
        "items": items.into_iter().map(|i| i.2).collect::<Vec<_>>(),
        "counts": counts, "cleared": cleared, "computed_at": now,
    }))
}

async fn list(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let is_super = a.is_super();
    let key: &'static str = if is_super { SUPERADMIN } else { "admin" };
    if let Some(v) = CACHE.get(&key).await {
        return Ok(Json(v));
    }
    let v = compute(&st, is_super).await?;
    CACHE.insert(key, v.clone()).await;
    Ok(Json(v))
}

/// `source:entity:urgency`, source known and visible to the caller.
fn check_fingerprint(fp: &str, is_super: bool) -> AppResult<()> {
    let bad = || AppError::unprocessable("invalid_fingerprint", "Unknown To-Do item");
    if fp.len() > 200 {
        return Err(bad());
    }
    let mut parts = fp.splitn(3, ':');
    let (Some(source), Some(entity), Some(urgency)) = (parts.next(), parts.next(), parts.next()) else { return Err(bad()) };
    let src = SOURCES.iter().find(|s| s.key == source).ok_or_else(bad)?;
    if !visible(src, is_super) {
        return Err(AppError::Forbidden);
    }
    if entity.is_empty() || !entity.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) || !URGENCIES.contains(&urgency) {
        return Err(bad());
    }
    Ok(())
}

async fn set_state(st: &AppState, a: &AdminUser, fp: &str, action: &str, days: Option<i32>) -> AppResult<Json<Value>> {
    check_fingerprint(fp, a.is_super())?;
    let mut tx = st.db.begin().await?;
    let before: Option<(Value,)> = sqlx::query_as("SELECT to_jsonb(d) FROM todo_dismissals d WHERE fingerprint = $1").bind(fp).fetch_optional(&mut *tx).await?;
    let (after,): (Value,) = sqlx::query_as(
        "INSERT INTO todo_dismissals (fingerprint, admin_id, action, until, at)
         VALUES ($1, $2, $3, CASE WHEN $4::int IS NULL THEN NULL ELSE now() + make_interval(days => $4::int) END, now())
         ON CONFLICT (fingerprint) DO UPDATE SET admin_id = EXCLUDED.admin_id, action = EXCLUDED.action, until = EXCLUDED.until, at = now()
         RETURNING to_jsonb(todo_dismissals)",
    )
    .bind(fp)
    .bind(a.id)
    .bind(action)
    .bind(days)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(&mut tx, &a.ctx(), &format!("todo.{action}"), "todo", Some(fp.to_string()), before.map(|b| b.0), Some(after.clone())).await?;
    tx.commit().await?;
    CACHE.invalidate_all();
    Ok(Json(json!({ "ok": true, "dismissal": after })))
}

async fn dismiss(State(st): State<AppState>, a: AdminUser, Path(fp): Path<String>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    set_state(&st, &a, &fp, "dismiss", None).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SnoozeIn {
    days: i32,
}

async fn snooze(State(st): State<AppState>, a: AdminUser, Path(fp): Path<String>, Json(b): Json<SnoozeIn>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    if ![1, 7].contains(&b.days) {
        return Err(AppError::unprocessable("invalid_snooze", "Snooze for 1 or 7 days"));
    }
    set_state(&st, &a, &fp, "snooze", Some(b.days)).await
}

async fn restore(State(st): State<AppState>, a: AdminUser, Path(fp): Path<String>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    check_fingerprint(&fp, a.is_super())?;
    let mut tx = st.db.begin().await?;
    let before: Option<(Value,)> =
        sqlx::query_as("DELETE FROM todo_dismissals WHERE fingerprint = $1 RETURNING to_jsonb(todo_dismissals)").bind(&fp).fetch_optional(&mut *tx).await?;
    if let Some((b,)) = before {
        audit::record(&mut tx, &a.ctx(), "todo.restore", "todo", Some(fp.clone()), Some(b), None).await?;
    }
    tx.commit().await?;
    CACHE.invalidate_all();
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BulkIn {
    fingerprints: Vec<String>,
}

const BULK_MAX: usize = 500;

/// The caller's live list (fresh, not cached): bulk actions only touch items the caller can see right
/// now, and exactly the ones they sent — never "everything server-side", so newly arrived items stay.
async fn bulk_targets(st: &AppState, a: &AdminUser, b: &BulkIn, want_cleared: bool) -> AppResult<(Vec<String>, usize)> {
    if b.fingerprints.is_empty() || b.fingerprints.len() > BULK_MAX {
        return Err(AppError::unprocessable("invalid_fingerprints", format!("Send 1–{BULK_MAX} items")));
    }
    for fp in &b.fingerprints {
        check_fingerprint(fp, a.is_super())?;
    }
    let live = compute(st, a.is_super()).await?;
    let mut ok: Vec<String> = live["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["cleared"].is_null() != want_cleared)
        .filter_map(|i| i["fingerprint"].as_str())
        .filter(|fp| b.fingerprints.iter().any(|x| x == fp))
        .map(str::to_string)
        .collect();
    ok.sort();
    ok.dedup();
    let skipped = b.fingerprints.len() - ok.len();
    Ok((ok, skipped))
}

async fn dismiss_all(State(st): State<AppState>, a: AdminUser, Json(b): Json<BulkIn>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let (fps, skipped) = bulk_targets(&st, &a, &b, false).await?;
    let mut tx = st.db.begin().await?;
    if !fps.is_empty() {
        sqlx::query(
            "INSERT INTO todo_dismissals (fingerprint, admin_id, action, until, at)
             SELECT f, $2, 'dismiss', NULL, now() FROM unnest($1::text[]) f
             ON CONFLICT (fingerprint) DO UPDATE SET admin_id = EXCLUDED.admin_id, action = 'dismiss', until = NULL, at = now()",
        )
        .bind(&fps)
        .bind(a.id)
        .execute(&mut *tx)
        .await?;
        audit::record(&mut tx, &a.ctx(), "todo.dismiss_all", "todo", None, None,
            Some(json!({ "count": fps.len(), "fingerprints": fps, "skipped": skipped }))).await?;
    }
    tx.commit().await?;
    CACHE.invalidate_all();
    Ok(Json(json!({ "ok": true, "dismissed": fps.len(), "skipped": skipped })))
}

async fn restore_all(State(st): State<AppState>, a: AdminUser, Json(b): Json<BulkIn>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let (fps, skipped) = bulk_targets(&st, &a, &b, true).await?;
    let mut tx = st.db.begin().await?;
    if !fps.is_empty() {
        sqlx::query("DELETE FROM todo_dismissals WHERE fingerprint = ANY($1)").bind(&fps).execute(&mut *tx).await?;
        audit::record(&mut tx, &a.ctx(), "todo.restore_all", "todo", None, None,
            Some(json!({ "count": fps.len(), "fingerprints": fps, "skipped": skipped }))).await?;
    }
    tx.commit().await?;
    CACHE.invalidate_all();
    Ok(Json(json!({ "ok": true, "restored": fps.len(), "skipped": skipped })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprints_validate() {
        assert!(check_fingerprint("low_stock:2b1c2a0e-1111-4c4c-9a9a-123456789abc:normal", false).is_ok());
        assert!(check_fingerprint("dead_stock:2026-11:low", false).is_ok());
        assert!(check_fingerprint("nope:x:low", true).is_err());
        assert!(check_fingerprint("low_stock:x:urgent", true).is_err());
        assert!(check_fingerprint("low_stock:a b:low", true).is_err());
        assert!(matches!(check_fingerprint("dispute_due:dp_1:critical", false), Err(AppError::Forbidden)));
        assert!(check_fingerprint("dispute_due:dp_1:critical", true).is_ok());
    }

    #[test]
    fn sources_are_unique_and_roles_differ() {
        let mut keys: Vec<_> = SOURCES.iter().map(|s| s.key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), SOURCES.len());
        assert!(build_sql(true).matches("UNION ALL").count() > build_sql(false).matches("UNION ALL").count());
    }
}
