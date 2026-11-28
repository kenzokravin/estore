//! Data section (FINANCE 28–29, superadmin): `GET /data/timeseries`.
//! Buckets are Australia/Sydney wall time (`date_trunc` on `AT TIME ZONE`), gap-filled with
//! `generate_series`. Order metrics come from `orders`/`order_items`; profit metrics from the ledger
//! (same accounts as the P&L). Every input is whitelisted to a static SQL fragment (S8).

use std::collections::HashMap;

use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use chrono::{Months, NaiveDate, NaiveDateTime};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;

use super::finance::PAID;
use crate::{
    attribution,
    auth::AdminUser,
    error::{AppError, AppResult},
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/data/timeseries", get(timeseries))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Metric {
    Orders,
    RevenueGross,
    RevenueNet,
    GrossProfit,
    Contribution,
    NetProfit,
    Aov,
    Units,
    NewCustomers,
    ReturningCustomers,
    Refunds,
}

const METRICS: [(&str, Metric); 11] = [
    ("orders", Metric::Orders),
    ("revenue_gross", Metric::RevenueGross),
    ("revenue_net", Metric::RevenueNet),
    ("gross_profit", Metric::GrossProfit),
    ("contribution", Metric::Contribution),
    ("net_profit", Metric::NetProfit),
    ("aov", Metric::Aov),
    ("units", Metric::Units),
    ("new_customers", Metric::NewCustomers),
    ("returning_customers", Metric::ReturningCustomers),
    ("refunds", Metric::Refunds),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Split {
    Channel,
    Collection,
    Product,
    CustomerType,
}

impl Metric {
    fn key(self) -> &'static str {
        METRICS.iter().find(|m| m.1 == self).map(|m| m.0).unwrap_or("orders")
    }
    fn is_ledger(self) -> bool {
        matches!(self, Metric::RevenueNet | Metric::GrossProfit | Metric::Contribution | Metric::NetProfit | Metric::Refunds)
    }
    fn unit(self) -> &'static str {
        match self {
            Metric::Orders | Metric::Units | Metric::NewCustomers | Metric::ReturningCustomers => "count",
            _ => "aud",
        }
    }
    /// Ledger lines aren't tied to a channel/product, and AOV per product is meaningless.
    fn splittable(self, s: Split) -> bool {
        match self {
            m if m.is_ledger() => false,
            Metric::Aov | Metric::NewCustomers | Metric::ReturningCustomers => matches!(s, Split::Channel | Split::CustomerType),
            _ => true,
        }
    }
    fn of(self, a: &Agg, l: &Ledger) -> i64 {
        match self {
            Metric::Orders => a.orders,
            Metric::RevenueGross => a.rev,
            Metric::Aov => if a.orders > 0 { a.rev / a.orders } else { 0 },
            Metric::Units => a.units,
            Metric::NewCustomers => a.new,
            Metric::ReturningCustomers => a.ret,
            Metric::RevenueNet => l.net,
            Metric::GrossProfit => l.gross,
            Metric::Contribution => l.contribution,
            Metric::NetProfit => l.net_profit,
            Metric::Refunds => l.refunds,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Grain {
    Hour,
    Day,
    Week,
    Month,
}

impl Grain {
    fn sql(self) -> &'static str {
        match self {
            Grain::Hour => "hour",
            Grain::Day => "day",
            Grain::Week => "week",
            Grain::Month => "month",
        }
    }
    /// Longest range (days, inclusive) allowed at this grain.
    fn max_days(self) -> i64 {
        match self {
            Grain::Hour => 14,
            Grain::Day => 731,
            Grain::Week => 3660,
            Grain::Month => 36600,
        }
    }
    fn auto(days: i64) -> Self {
        match days {
            ..=2 => Grain::Hour,
            3..=92 => Grain::Day,
            93..=731 => Grain::Week,
            _ => Grain::Month,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TsQ {
    metrics: String,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    grain: Option<String>,
    compare: Option<String>,
    split: Option<String>,
}

#[derive(Default, Clone, Copy)]
struct Agg {
    orders: i64,
    rev: i64,
    units: i64,
    new: i64,
    ret: i64,
}

impl Agg {
    fn add(&mut self, o: &Agg) {
        self.orders += o.orders;
        self.rev += o.rev;
        self.units += o.units;
        self.new += o.new;
        self.ret += o.ret;
    }
}

#[derive(Default, Clone, Copy)]
struct Ledger {
    net: i64,
    gross: i64,
    contribution: i64,
    net_profit: i64,
    refunds: i64,
}

const TZ: &str = "'Australia/Sydney'";

/// `$1` from date, `$2` to date (inclusive), local. Bucket mode: one row per grain step; total mode
/// (`grain = None`): one constant bucket.
fn bucket_series(g: Option<Grain>) -> String {
    match g {
        Some(g) => format!(
            "SELECT generate_series(date_trunc('{g}', $1::date::timestamp), date_trunc('{g}', ($2::date + 1)::timestamp - interval '1 second'),
                                    interval '1 {g}') AS t",
            g = g.sql()
        ),
        None => "SELECT 'epoch'::timestamp AS t".into(),
    }
}

fn bucket_of(col: &str, g: Option<Grain>) -> String {
    match g {
        Some(g) => format!("date_trunc('{}', {col} AT TIME ZONE {TZ})", g.sql()),
        None => "'epoch'::timestamp".into(),
    }
}

fn range(col: &str) -> String {
    format!("{col} >= ($1::date::timestamp AT TIME ZONE {TZ}) AND {col} < (($2::date + 1)::timestamp AT TIME ZONE {TZ})")
}

fn order_sql(g: Option<Grain>, split: Option<Split>) -> String {
    let (key, rev, units, joins) = match split {
        None => (
            "NULL::text",
            "o.total_aud",
            "(SELECT COALESCE(sum(qty), 0) FROM order_items WHERE order_id = o.id)",
            "",
        ),
        Some(Split::Channel) => ("o.channel", "o.total_aud", "(SELECT COALESCE(sum(qty), 0) FROM order_items WHERE order_id = o.id)", ""),
        Some(Split::CustomerType) => (
            "CASE WHEN o.org_id IS NOT NULL THEN 'Operator' WHEN o.channel = 'agentic' THEN 'Agentic' ELSE 'Retail' END",
            "o.total_aud",
            "(SELECT COALESCE(sum(qty), 0) FROM order_items WHERE order_id = o.id)",
            "",
        ),
        // Item revenue in AUD (line share of the order's AUD total; pre-discount, ex shipping).
        Some(Split::Product) => (
            "COALESCE(pr.title, oi.title)",
            "(oi.line * o.total_aud / NULLIF(o.total, 0))",
            "oi.qty",
            "JOIN order_items oi ON oi.order_id = o.id LEFT JOIN variants v ON v.id = oi.variant_id LEFT JOIN products pr ON pr.id = v.product_id",
        ),
        Some(Split::Collection) => (
            "COALESCE(c.title, 'No Collection')",
            "(oi.line * o.total_aud / NULLIF(o.total, 0))",
            "oi.qty",
            "JOIN order_items oi ON oi.order_id = o.id LEFT JOIN variants v ON v.id = oi.variant_id
             LEFT JOIN collection_products cp ON cp.product_id = v.product_id LEFT JOIN collections c ON c.id = cp.collection_id",
        ),
    };
    format!(
        "WITH b AS ({series}),
         o AS (
            SELECT {bucket} AS t, {key} AS k, o.id, {rev} AS rev, {units} AS units, o.customer_id,
                   NOT EXISTS (SELECT 1 FROM orders p WHERE p.customer_id = o.customer_id AND p.{PAID}
                                 AND (p.created_at, p.id) < (o.created_at, o.id)) AS first
            FROM orders o {joins}
            WHERE o.{PAID} AND {range})
         SELECT b.t, o.k, count(DISTINCT o.id)::bigint, COALESCE(sum(o.rev), 0)::bigint, COALESCE(sum(o.units), 0)::bigint,
                (count(DISTINCT o.customer_id) FILTER (WHERE o.first))::bigint,
                (count(DISTINCT o.customer_id) FILTER (WHERE NOT o.first))::bigint
         FROM b LEFT JOIN o ON o.t = b.t
         GROUP BY b.t, o.k ORDER BY b.t",
        series = bucket_series(g),
        bucket = bucket_of("o.created_at", g),
        range = range("o.created_at"),
    )
}

fn ledger_sql(g: Option<Grain>) -> String {
    format!(
        "WITH b AS ({series}),
         l AS (SELECT {bucket} AS t, account, sum(debit - credit) AS bal FROM ledger_entries WHERE {range} GROUP BY 1, 2)
         SELECT b.t,
           COALESCE(-sum(bal) FILTER (WHERE account IN ('sales', 'refunds', 'discounts')), 0)::bigint,
           COALESCE(-sum(bal) FILTER (WHERE account IN ('sales', 'refunds', 'discounts', 'cogs')), 0)::bigint,
           COALESCE(-sum(bal) FILTER (WHERE account IN ('sales', 'refunds', 'discounts', 'cogs', 'stripe_fees', 'shipping_cost', 'commission')), 0)::bigint,
           COALESCE(-sum(bal) FILTER (WHERE account IN ('sales', 'refunds', 'discounts', 'cogs', 'stripe_fees', 'shipping_cost', 'commission')
                                          OR account LIKE 'expense:%'), 0)::bigint,
           COALESCE(sum(bal) FILTER (WHERE account = 'refunds'), 0)::bigint
         FROM b LEFT JOIN l ON l.t = b.t GROUP BY b.t ORDER BY b.t",
        series = bucket_series(g),
        bucket = bucket_of("at", g),
        range = range("at"),
    )
}

type OrderRow = (NaiveDateTime, Option<String>, i64, i64, i64, i64, i64);
type LedgerRow = (NaiveDateTime, i64, i64, i64, i64, i64);

/// Buckets in order + per split key (None = unsplit) aggregates per bucket.
struct OrderData {
    buckets: Vec<NaiveDateTime>,
    by_key: Vec<(Option<String>, Vec<Agg>)>,
}

async fn order_data(conn: &mut PgConnection, from: NaiveDate, to: NaiveDate, g: Option<Grain>, split: Option<Split>) -> AppResult<OrderData> {
    let rows: Vec<OrderRow> = sqlx::query_as(&order_sql(g, split)).bind(from).bind(to).fetch_all(conn).await?;
    let mut buckets: Vec<NaiveDateTime> = rows.iter().map(|r| r.0).collect();
    buckets.dedup();
    let idx: HashMap<NaiveDateTime, usize> = buckets.iter().enumerate().map(|(i, t)| (*t, i)).collect();
    let mut keys: HashMap<Option<String>, Vec<Agg>> = HashMap::new();
    if split.is_none() {
        keys.insert(None, vec![Agg::default(); buckets.len()]);
    }
    for r in &rows {
        // Split mode: k = NULL only on empty (gap-filled) buckets.
        if split.is_some() && r.1.is_none() {
            continue;
        }
        let key = r.1.as_ref().map(|k| if split == Some(Split::Channel) { attribution::label(k).to_string() } else { k.clone() });
        let v = keys.entry(key).or_insert_with(|| vec![Agg::default(); buckets.len()]);
        v[idx[&r.0]].add(&Agg { orders: r.2, rev: r.3, units: r.4, new: r.5, ret: r.6 });
    }
    Ok(OrderData { buckets, by_key: keys.into_iter().collect() })
}

async fn ledger_data(conn: &mut PgConnection, from: NaiveDate, to: NaiveDate, g: Option<Grain>) -> AppResult<(Vec<NaiveDateTime>, Vec<Ledger>)> {
    let rows: Vec<LedgerRow> = sqlx::query_as(&ledger_sql(g)).bind(from).bind(to).fetch_all(conn).await?;
    Ok((
        rows.iter().map(|r| r.0).collect(),
        rows.iter().map(|r| Ledger { net: r.1, gross: r.2, contribution: r.3, net_profit: r.4, refunds: r.5 }).collect(),
    ))
}

const TOP_KEYS: usize = 5;

/// Series for one range: `[{metric, split, points:[{t, v}]}]` + per-metric totals (and per split key).
async fn build(
    conn: &mut PgConnection,
    metrics: &[Metric],
    from: NaiveDate,
    to: NaiveDate,
    g: Grain,
    split: Option<Split>,
    keep: Option<&[String]>,
) -> AppResult<(Vec<Value>, HashMap<&'static str, i64>, Vec<String>)> {
    let need_orders = metrics.iter().any(|m| !m.is_ledger());
    let need_ledger = metrics.iter().any(|m| m.is_ledger());
    let mut out = vec![];
    let mut totals = HashMap::new();
    let mut kept: Vec<String> = vec![];
    let fmt = |t: &NaiveDateTime| t.format("%Y-%m-%dT%H:%M:%S").to_string();

    if need_ledger {
        let (buckets, vals) = ledger_data(conn, from, to, Some(g)).await?;
        let (_, tot) = ledger_data(conn, from, to, None).await?;
        let tot = tot.first().copied().unwrap_or_default();
        for m in metrics.iter().filter(|m| m.is_ledger()) {
            let points: Vec<Value> = buckets.iter().zip(&vals).map(|(t, l)| json!({"t": fmt(t), "v": m.of(&Agg::default(), l)})).collect();
            out.push(json!({"metric": m.key(), "unit": m.unit(), "split": null, "points": points}));
            totals.insert(m.key(), m.of(&Agg::default(), &tot));
        }
    }
    if need_orders {
        let om: Vec<Metric> = metrics.iter().copied().filter(|m| !m.is_ledger()).collect();
        let data = order_data(conn, from, to, Some(g), split).await?;
        let tot = order_data(conn, from, to, None, None).await?;
        let overall = tot.by_key.first().and_then(|k| k.1.first().copied()).unwrap_or_default();
        for m in &om {
            totals.insert(m.key(), m.of(&overall, &Ledger::default()));
        }
        let mut series: Vec<(Option<String>, Vec<Agg>)> = data.by_key;
        if split.is_some() {
            // Rank keys by the first metric's total; keep the top few (or the caller's list, for
            // compare ranges), fold the rest into "Other".
            let rank_by = om[0];
            series.sort_by_key(|(_, v)| {
                let mut a = Agg::default();
                v.iter().for_each(|x| a.add(x));
                std::cmp::Reverse(rank_by.of(&a, &Ledger::default()))
            });
            let wanted: Vec<String> = match keep {
                Some(k) => k.iter().filter(|k| *k != "Other").cloned().collect(),
                None => series.iter().filter_map(|s| s.0.clone()).take(TOP_KEYS).collect(),
            };
            let mut other = vec![Agg::default(); data.buckets.len()];
            let mut any_other = false;
            let mut top: Vec<(Option<String>, Vec<Agg>)> = vec![];
            for (k, v) in series {
                if k.as_ref().is_some_and(|k| wanted.contains(k)) {
                    top.push((k, v));
                } else {
                    any_other = true;
                    other.iter_mut().zip(&v).for_each(|(o, x)| o.add(x));
                }
            }
            // Stable order = wanted order; missing keys → zeros so compare lines line up.
            let mut ordered: Vec<(Option<String>, Vec<Agg>)> = wanted
                .iter()
                .map(|w| {
                    let v = top.iter().find(|t| t.0.as_deref() == Some(w)).map(|t| t.1.clone()).unwrap_or_else(|| vec![Agg::default(); data.buckets.len()]);
                    (Some(w.clone()), v)
                })
                .collect();
            if any_other || keep.is_some_and(|k| k.iter().any(|x| x == "Other")) {
                ordered.push((Some("Other".into()), other));
            }
            series = ordered;
            kept = series.iter().filter_map(|s| s.0.clone()).collect();
        }
        for m in &om {
            for (k, v) in &series {
                let points: Vec<Value> = data.buckets.iter().zip(v).map(|(t, a)| json!({"t": fmt(t), "v": m.of(a, &Ledger::default())})).collect();
                let mut total = Agg::default();
                v.iter().for_each(|x| total.add(x));
                out.push(json!({"metric": m.key(), "unit": m.unit(), "split": k, "points": points,
                    "total": if k.is_some() { json!(m.of(&total, &Ledger::default())) } else { Value::Null }}));
            }
        }
    }
    // Keep the caller's metric order.
    out.sort_by_key(|s| metrics.iter().position(|m| s["metric"] == m.key()).unwrap_or(0));
    Ok((out, totals, kept))
}

async fn timeseries(State(st): State<AppState>, a: AdminUser, Query(q): Query<TsQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let mut metrics: Vec<Metric> = vec![];
    for m in q.metrics.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let found = METRICS.iter().find(|x| x.0 == m).ok_or_else(|| AppError::unprocessable("invalid_metric", format!("Unknown metric `{m}`")))?;
        if !metrics.contains(&found.1) {
            metrics.push(found.1);
        }
    }
    if metrics.is_empty() || metrics.len() > 4 {
        return Err(AppError::unprocessable("invalid_metric", "Pick 1–4 metrics"));
    }
    let split = match q.split.as_deref().filter(|s| !s.is_empty() && *s != "none") {
        None => None,
        Some("channel") => Some(Split::Channel),
        Some("collection") => Some(Split::Collection),
        Some("product") => Some(Split::Product),
        Some("customer_type") => Some(Split::CustomerType),
        Some(_) => return Err(AppError::unprocessable("invalid_split", "Split by channel, collection, product or customer_type")),
    };
    if let Some(s) = split {
        if let Some(m) = metrics.iter().find(|m| !m.splittable(s)) {
            return Err(AppError::unprocessable("split_unsupported", format!("`{}` can't be split that way", m.key())));
        }
    }
    let compare = match q.compare.as_deref().filter(|s| !s.is_empty() && *s != "none") {
        None => None,
        Some(c @ ("prev" | "yoy")) => Some(c),
        Some(_) => return Err(AppError::unprocessable("invalid_compare", "Compare to prev or yoy")),
    };

    let mut tx = st.db.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '30s'").execute(&mut *tx).await?;
    let (today, earliest): (NaiveDate, Option<NaiveDate>) = sqlx::query_as(
        "SELECT (now() AT TIME ZONE 'Australia/Sydney')::date,
                (LEAST((SELECT min(created_at) FROM orders), (SELECT min(at) FROM ledger_entries)) AT TIME ZONE 'Australia/Sydney')::date",
    )
    .fetch_one(&mut *tx)
    .await?;
    let to = q.to.unwrap_or(today);
    let from = q.from.unwrap_or_else(|| earliest.unwrap_or(to).min(to));
    if from > to {
        return Err(AppError::unprocessable("invalid_range", "`from` must be on or before `to`"));
    }
    let days = (to - from).num_days() + 1;
    let grain = match q.grain.as_deref().filter(|s| !s.is_empty() && *s != "auto") {
        None => Grain::auto(days),
        Some("hour") => Grain::Hour,
        Some("day") => Grain::Day,
        Some("week") => Grain::Week,
        Some("month") => Grain::Month,
        Some(_) => return Err(AppError::unprocessable("invalid_grain", "Grain is auto, hour, day, week or month")),
    };
    if days > grain.max_days() {
        return Err(AppError::unprocessable(
            "range_too_large",
            format!("{} grain covers at most {} days — pick a coarser grain", grain.sql(), grain.max_days()),
        ));
    }

    let (series, totals, kept) = build(&mut tx, &metrics, from, to, grain, split, None).await?;
    let mut cmp = Value::Null;
    let mut cmp_totals: HashMap<&'static str, i64> = HashMap::new();
    if let Some(kind) = compare {
        let (cf, ct) = if kind == "yoy" {
            (from.checked_sub_months(Months::new(12)).unwrap_or(from), to.checked_sub_months(Months::new(12)).unwrap_or(to))
        } else {
            (from - chrono::Duration::days(days), from - chrono::Duration::days(1))
        };
        let (cs, ctot, _) = build(&mut tx, &metrics, cf, ct, grain, split, split.map(|_| kept.as_slice())).await?;
        cmp = json!({ "kind": kind, "from": cf, "to": ct, "series": cs });
        cmp_totals = ctot;
    }
    tx.commit().await?;

    let totals_json: serde_json::Map<String, Value> = metrics
        .iter()
        .map(|m| {
            let cur = totals.get(m.key()).copied().unwrap_or(0);
            let prev = cmp_totals.get(m.key()).copied();
            let delta = prev.filter(|p| *p != 0).map(|p| ((cur - p) as f64 / p.abs() as f64 * 1000.0).round() / 10.0);
            (m.key().to_string(), json!({ "value": cur, "compare": prev, "delta_pct": delta, "unit": m.unit() }))
        })
        .collect();
    Ok(Json(json!({
        "grain": grain.sql(), "tz": "Australia/Sydney", "from": from, "to": to, "earliest": earliest,
        "metrics": metrics.iter().map(|m| m.key()).collect::<Vec<_>>(),
        "split": q.split.as_deref().filter(|s| !s.is_empty() && *s != "none"), "series": series, "compare": cmp, "totals": totals_json,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_grain_and_caps() {
        assert_eq!(Grain::auto(1), Grain::Hour);
        assert_eq!(Grain::auto(30), Grain::Day);
        assert_eq!(Grain::auto(365), Grain::Week);
        assert_eq!(Grain::auto(1000), Grain::Month);
        assert!(Grain::Day.max_days() >= 731 && Grain::Hour.max_days() < 31);
    }

    #[test]
    fn split_rules() {
        assert!(Metric::Orders.splittable(Split::Product));
        assert!(!Metric::NetProfit.splittable(Split::Channel));
        assert!(!Metric::Aov.splittable(Split::Product));
        assert!(Metric::Aov.splittable(Split::Channel));
    }
}
