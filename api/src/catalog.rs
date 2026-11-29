//! Catalogue loaders shared by public routes, cart, agent feed and MCP.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    error::AppResult,
    money::{self, Fx, Money},
};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Image {
    pub url: String,
    pub alt: String,
    pub width: i32,
    pub height: i32,
    pub srcset: Option<String>,
    /// Product photos only: the colour option value this photo shows (PLAN 71); omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[sqlx(default)]
    pub colour: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProductSummary {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub price: Money,
    pub compare_at: Option<Money>,
    pub image: Option<Image>,
    pub hover_image: Option<Image>,
    pub featured: bool,
    pub badges: Vec<String>,
    /// mens | womens | unisex | kids, or null (PLAN 63) — shown above the title on listing cards.
    pub gender: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Variant {
    pub id: Uuid,
    pub sku: String,
    pub options: Value,
    pub price: Money,
    pub compare_at: Option<Money>,
    pub in_stock: bool,
    pub stock: i32,
    /// GTIN-8/12/13/14 when assigned (PLAN 39) — storefront JSON-LD + agent feeds.
    pub gtin: Option<String>,
    #[serde(skip)]
    pub weight_g: Option<i32>,
    /// Live sale setting this price (agent feeds add its effective dates).
    #[serde(skip)]
    pub sale_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OptionDef {
    pub name: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Seo {
    pub title: String,
    pub description: String,
    pub og_image: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CollectionRef {
    pub slug: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Product {
    #[serde(flatten)]
    pub summary: ProductSummary,
    pub description_html: String,
    pub specs: Value,
    /// mens | womens | unisex | kids (PLAN 63).
    pub gender: Option<String>,
    pub options: Vec<OptionDef>,
    pub variants: Vec<Variant>,
    pub images: Vec<Image>,
    pub collections: Vec<CollectionRef>,
    /// Resolved size chart: product override, else the shared chart (`{name, unit, columns, rows, length_columns?}`).
    pub size_chart: Option<Value>,
    pub seo: Seo,
}

#[derive(Debug, Clone, FromRow)]
pub struct ProductRow {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub description_html: String,
    pub specs: Value,
    pub featured: bool,
    pub badges: Vec<String>,
    pub seo_title: Option<String>,
    pub seo_description: Option<String>,
    pub og_image: Option<String>,
    pub gender: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct VariantRow {
    pub id: Uuid,
    pub product_id: Uuid,
    pub sku: String,
    pub options: Value,
    pub price: i64,
    pub compare_at: Option<i64>,
    pub stock: i32,
    pub gtin: Option<String>,
    pub weight_g: Option<i32>,
}

#[derive(Debug, Clone, FromRow)]
struct ImageRow {
    product_id: Uuid,
    url: String,
    alt: String,
    width: i32,
    height: i32,
    srcset: Option<String>,
    colour: Option<String>,
}

const PRODUCT_COLS: &str = "id, slug, title, subtitle, description_html, specs, featured, badges, seo_title, seo_description, og_image, gender";
const VARIANT_COLS: &str = "id, product_id, sku, options, price, compare_at, stock, gtin, weight_g";

/// Operator contract pricing.
#[derive(Debug, Clone)]
pub struct OrgPricing {
    pub discount_pct: i32,
    pub prices: HashMap<Uuid, (i64, i32)>, // variant → (AUD price, moq)
}

/// Everything needed to price a variant for one request.
#[derive(Debug, Clone)]
pub struct Pricing {
    pub fx: Fx,
    pub currency: String,
    pub org: Option<OrgPricing>,
    overrides: HashMap<Uuid, (i64, Option<i64>)>,
    /// Live sales per variant.
    sales: HashMap<Uuid, Vec<money::SaleRule>>,
}

impl Pricing {
    pub async fn load(db: &PgPool, currency: &str, org_id: Option<Uuid>) -> AppResult<Self> {
        let fx = Fx::load(db).await?;
        let org = match org_id {
            Some(id) => {
                let (discount_pct,): (i32,) = sqlx::query_as("SELECT discount_pct FROM orgs WHERE id = $1")
                    .bind(id)
                    .fetch_one(db)
                    .await?;
                let rows: Vec<(Uuid, i64, i32)> =
                    sqlx::query_as("SELECT variant_id, price, moq FROM org_prices WHERE org_id = $1")
                        .bind(id)
                        .fetch_all(db)
                        .await?;
                Some(OrgPricing {
                    discount_pct,
                    prices: rows.into_iter().map(|(v, p, m)| (v, (p, m))).collect(),
                })
            }
            None => None,
        };
        let rows: Vec<(Uuid, Uuid, String, i64, bool)> = sqlx::query_as(
            "SELECT s.variant_id, sa.id, sa.type, sa.value, sa.block_codes
             FROM sale_variant_snapshot s JOIN sales sa ON sa.id = s.sale_id WHERE sa.status = 'live'",
        )
        .fetch_all(db)
        .await?;
        let mut sales: HashMap<Uuid, Vec<money::SaleRule>> = HashMap::new();
        for (vid, sale_id, kind, value, block_codes) in rows {
            sales.entry(vid).or_default().push(money::SaleRule { sale_id, kind, value, block_codes });
        }
        Ok(Self { fx, currency: currency.to_string(), org, overrides: HashMap::new(), sales })
    }

    /// Operator contract price in AUD, if any.
    fn contract_aud(&self, v: &VariantRow) -> Option<i64> {
        self.org.as_ref().map(|o| match o.prices.get(&v.id) {
            Some((p, _)) => *p,
            None => v.price * (100 - o.discount_pct as i64) / 100,
        })
    }

    /// Effective price in the request currency (S1: the one place prices are decided).
    pub fn effective(&self, v: &VariantRow) -> money::Effective {
        let (list, cmp) = money::resolve(&self.fx, v.price, v.compare_at, self.overrides.get(&v.id).copied(), &self.currency);
        let contract = self.contract_aud(v).map(|c| self.fx.convert(c, &self.currency));
        let sales = self.sales.get(&v.id).map(Vec::as_slice).unwrap_or_default();
        money::effective(&self.fx, list.amount, cmp.map(|c| c.amount), contract, sales, &self.currency)
    }

    /// The live sale setting this variant's price, if any.
    pub fn sale_of(&self, v: &VariantRow) -> Option<money::SaleRule> {
        self.effective(v).sale
    }


    /// Preload per-currency overrides for these variants.
    pub async fn preload(&mut self, db: &PgPool, variant_ids: &[Uuid]) -> AppResult<()> {
        if self.currency == money::BASE || variant_ids.is_empty() {
            return Ok(());
        }
        let rows: Vec<(Uuid, i64, Option<i64>)> = sqlx::query_as(
            "SELECT variant_id, price, compare_at FROM variant_prices WHERE currency = $1 AND variant_id = ANY($2)",
        )
        .bind(&self.currency)
        .bind(variant_ids)
        .fetch_all(db)
        .await?;
        self.overrides.extend(rows.into_iter().map(|(v, p, c)| (v, (p, c))));
        Ok(())
    }

    /// Effective AUD unit price (contract and live sales applied) — for AUD totals/thresholds.
    pub fn aud_unit(&self, v: &VariantRow) -> i64 {
        let sales = self.sales.get(&v.id).map(Vec::as_slice).unwrap_or_default();
        money::effective(&self.fx, v.price, v.compare_at, self.contract_aud(v), sales, money::BASE).price
    }

    pub fn moq(&self, variant_id: Uuid) -> i32 {
        self.org.as_ref().and_then(|o| o.prices.get(&variant_id)).map(|(_, m)| *m).unwrap_or(1)
    }

    pub fn variant(&self, v: &VariantRow) -> (Money, Option<Money>) {
        let e = self.effective(v);
        (Money::new(e.price, &self.currency), e.compare_at.map(|c| Money::new(c, &self.currency)))
    }
}

pub async fn variants_for(db: &PgPool, product_ids: &[Uuid]) -> AppResult<Vec<VariantRow>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {VARIANT_COLS} FROM variants WHERE product_id = ANY($1) ORDER BY position, sku"
    ))
    .bind(product_ids)
    .fetch_all(db)
    .await?)
}

pub async fn variant_rows(db: &PgPool, ids: &[Uuid]) -> AppResult<Vec<VariantRow>> {
    Ok(sqlx::query_as(&format!("SELECT {VARIANT_COLS} FROM variants WHERE id = ANY($1)"))
        .bind(ids)
        .fetch_all(db)
        .await?)
}

async fn images_for(db: &PgPool, product_ids: &[Uuid]) -> AppResult<HashMap<Uuid, Vec<Image>>> {
    let rows: Vec<ImageRow> = sqlx::query_as(
        "SELECT product_id, url, alt, width, height, srcset, colour FROM product_images
         WHERE product_id = ANY($1) ORDER BY position",
    )
    .bind(product_ids)
    .fetch_all(db)
    .await?;
    let mut map: HashMap<Uuid, Vec<Image>> = HashMap::new();
    for r in rows {
        map.entry(r.product_id).or_default().push(Image {
            url: r.url,
            alt: r.alt,
            width: r.width,
            height: r.height,
            srcset: r.srcset,
            colour: r.colour,
        });
    }
    Ok(map)
}

fn summarize(
    p: &ProductRow,
    variants: &[&VariantRow],
    images: Option<&Vec<Image>>,
    pricing: &Pricing,
) -> ProductSummary {
    let priced: Vec<(Money, Option<Money>)> = variants.iter().map(|v| pricing.variant(v)).collect();
    let cheapest = priced.iter().min_by_key(|(m, _)| m.amount).cloned();
    let (price, compare_at) = cheapest.unwrap_or_else(|| (Money::new(0, &pricing.currency), None));
    let mut badges = p.badges.clone();
    let on_sale = priced.iter().any(|(m, c)| c.as_ref().is_some_and(|c| c.amount > m.amount));
    if on_sale && !badges.iter().any(|b| b == "sale") {
        badges.push("sale".into());
    }
    if !variants.is_empty() && variants.iter().all(|v| v.stock <= 0) {
        badges.push("sold_out".into());
    }
    ProductSummary {
        id: p.id,
        slug: p.slug.clone(),
        title: p.title.clone(),
        subtitle: p.subtitle.clone(),
        price,
        compare_at: compare_at.filter(|c| c.amount > 0),
        image: images.and_then(|i| i.first().cloned()),
        hover_image: images.and_then(|i| i.get(1).cloned()),
        featured: p.featured,
        badges,
        gender: p.gender.clone(),
    }
}

/// Load summaries for products in the given order.
pub async fn summaries(db: &PgPool, pricing: &mut Pricing, ids: &[Uuid]) -> AppResult<Vec<ProductSummary>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let rows: Vec<ProductRow> =
        sqlx::query_as(&format!("SELECT {PRODUCT_COLS} FROM products WHERE id = ANY($1)"))
            .bind(ids)
            .fetch_all(db)
            .await?;
    let variants = variants_for(db, ids).await?;
    pricing.preload(db, &variants.iter().map(|v| v.id).collect::<Vec<_>>()).await?;
    let images = images_for(db, ids).await?;
    let by_id: HashMap<Uuid, &ProductRow> = rows.iter().map(|r| (r.id, r)).collect();
    Ok(ids
        .iter()
        .filter_map(|id| by_id.get(id))
        .map(|p| {
            let vs: Vec<&VariantRow> = variants.iter().filter(|v| v.product_id == p.id).collect();
            summarize(p, &vs, images.get(&p.id), pricing)
        })
        .collect())
}

pub async fn product_by_slug(db: &PgPool, pricing: &mut Pricing, slug: &str) -> AppResult<Option<Product>> {
    let id: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM products WHERE slug = $1 AND status = 'active'")
        .bind(slug)
        .fetch_optional(db)
        .await?;
    let Some((id,)) = id else { return Ok(None) };
    Ok(products_full(db, pricing, &[id]).await?.into_iter().next())
}

/// Full products for many ids in a fixed number of queries (no N+1), in `ids` order.
pub async fn products_full(db: &PgPool, pricing: &mut Pricing, ids: &[Uuid]) -> AppResult<Vec<Product>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let rows: Vec<ProductRow> = sqlx::query_as(&format!(
        "SELECT {PRODUCT_COLS} FROM products WHERE id = ANY($1) AND status = 'active'"
    ))
    .bind(ids)
    .fetch_all(db)
    .await?;
    let variants = variants_for(db, ids).await?;
    pricing.preload(db, &variants.iter().map(|v| v.id).collect::<Vec<_>>()).await?;
    let mut images = images_for(db, ids).await?;
    let options: Vec<(Uuid, String, Vec<String>)> =
        sqlx::query_as("SELECT product_id, name, vals FROM product_options WHERE product_id = ANY($1) ORDER BY position")
            .bind(ids)
            .fetch_all(db)
            .await?;
    let collections: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT cp.product_id, c.slug, c.title FROM collections c JOIN collection_products cp ON cp.collection_id = c.id
         WHERE cp.product_id = ANY($1) ORDER BY c.sort",
    )
    .bind(ids)
    .fetch_all(db)
    .await?;
    let charts: HashMap<Uuid, Value> = sqlx::query_as::<_, (Uuid, Value)>(
        "SELECT p.id, COALESCE(p.size_chart, sc.data) || jsonb_build_object('name', CASE WHEN p.size_chart IS NULL THEN sc.name END)
         FROM products p LEFT JOIN size_charts sc ON sc.id = p.size_chart_id
         WHERE p.id = ANY($1) AND COALESCE(p.size_chart, sc.data) IS NOT NULL",
    )
    .bind(ids)
    .fetch_all(db)
    .await?
    .into_iter()
    .collect();

    let by_id: HashMap<Uuid, ProductRow> = rows.into_iter().map(|r| (r.id, r)).collect();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let Some(p) = by_id.get(id).cloned() else { continue };
        let imgs = images.remove(id).unwrap_or_default();
        let vs: Vec<&VariantRow> = variants.iter().filter(|v| v.product_id == p.id).collect();
        let summary = summarize(&p, &vs, Some(&imgs), pricing);
        let variants_out = vs
            .iter()
            .map(|v| {
                let e = pricing.effective(v);
                let cur = &pricing.currency;
                Variant {
                    id: v.id,
                    sku: v.sku.clone(),
                    options: v.options.clone(),
                    price: Money::new(e.price, cur),
                    compare_at: e.compare_at.map(|c| Money::new(c, cur)),
                    in_stock: v.stock > 0,
                    stock: v.stock,
                    gtin: v.gtin.clone(),
                    weight_g: v.weight_g,
                    sale_id: e.sale.map(|s| s.sale_id),
                }
            })
            .collect();
        let plain_desc = strip_html(&p.description_html);
        out.push(Product {
            seo: Seo {
                title: p.seo_title.clone().unwrap_or_else(|| format!("{} | Southstar", p.title)),
                description: p.seo_description.clone().unwrap_or_else(|| truncate(&plain_desc, 155)),
                og_image: p.og_image.clone().or_else(|| imgs.first().map(|i| i.url.clone())),
            },
            summary,
            description_html: p.description_html,
            specs: p.specs,
            gender: p.gender,
            options: options
                .iter()
                .filter(|o| o.0 == *id)
                .map(|o| OptionDef { name: o.1.clone(), values: o.2.clone() })
                .collect(),
            variants: variants_out,
            images: imgs,
            collections: collections
                .iter()
                .filter(|c| c.0 == *id)
                .map(|c| CollectionRef { slug: c.1.clone(), title: c.2.clone() })
                .collect(),
            size_chart: charts.get(id).cloned(),
        });
    }
    Ok(out)
}

pub fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let t: String = s.chars().take(n - 1).collect();
    format!("{}…", t.trim_end())
}

/// Sanitise admin-submitted rich HTML (Tiptap output).
pub fn sanitize(html: &str) -> String {
    ammonia::Builder::default()
        .add_tags(["iframe", "figure", "figcaption"])
        .add_tag_attributes("iframe", ["src", "width", "height", "allowfullscreen", "title"])
        .add_tag_attributes("img", ["src", "alt", "width", "height", "loading", "srcset", "sizes"])
        .add_tags(["span"])
        .add_generic_attributes(["class", "data-product"])
        .url_relative(ammonia::UrlRelative::PassThrough)
        .attribute_filter(|el, attr, value| {
            if el == "iframe" && attr == "src" {
                let ok = ["https://www.youtube.com/embed/", "https://www.youtube-nocookie.com/embed/"]
                    .iter()
                    .any(|p| value.starts_with(p));
                return ok.then(|| value.into());
            }
            Some(value.into())
        })
        .clean(html)
        .to_string()
}

/// Expand `[[product:slug]]` shortcodes (rich text) into product card HTML. Unknown slugs are dropped.
pub async fn render_shortcodes(db: &PgPool, html: &str) -> AppResult<String> {
    const OPEN: &str = "[[product:";
    if !html.contains(OPEN) {
        return Ok(html.to_string());
    }
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find(OPEN) {
        out.push_str(&rest[..start]);
        let after = &rest[start + OPEN.len()..];
        let Some(end) = after.find("]]") else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let slug = after[..end].trim();
        rest = &after[end + 2..];
        let row: Option<(String, String, Option<String>, Option<String>, Option<i64>)> = sqlx::query_as(
            "SELECT p.slug, p.title,
                    (SELECT url FROM product_images WHERE product_id = p.id ORDER BY position LIMIT 1),
                    (SELECT alt FROM product_images WHERE product_id = p.id ORDER BY position LIMIT 1),
                    (SELECT min(price) FROM variants WHERE product_id = p.id)
             FROM products p WHERE p.slug = $1 AND p.status = 'active'",
        )
        .bind(slug)
        .fetch_optional(db)
        .await?;
        if let Some((slug, title, img, alt, price)) = row {
            let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
            let img = img
                .map(|u| format!("<img src=\"{}\" alt=\"{}\" loading=\"lazy\">", esc(&u), esc(alt.as_deref().unwrap_or(&title))))
                .unwrap_or_default();
            out.push_str(&format!(
                "<a class=\"product-card-inline\" data-product=\"{s}\" href=\"/products/{s}\">{img}<span class=\"pc-title\">{t}</span><span class=\"pc-price\">{p}</span></a>",
                s = esc(&slug),
                t = esc(&title),
                p = price.map(|p| money::format(p, money::BASE)).unwrap_or_default()
            ));
        }
    }
    out.push_str(rest);
    Ok(out)
}

/// Shortcodes → sanitise. Use for every admin-submitted rich text field.
pub async fn rich(db: &PgPool, html: &str) -> AppResult<String> {
    Ok(sanitize(&render_shortcodes(db, html).await?))
}
