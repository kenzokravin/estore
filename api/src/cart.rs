//! Cart pricing: lines, operator pricing, discount, totals.

use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::Customer,
    catalog::{self, Image, Pricing, VariantRow},
    discounts::{self, Applied, Buyer, DiscountRow, Line},
    error::AppResult,
    money::Money,
    settings,
};

#[derive(Debug, Clone, Serialize)]
pub struct CartItemView {
    pub id: Uuid,
    pub variant_id: Uuid,
    pub product_slug: String,
    pub title: String,
    pub options: Value,
    pub image: Option<Image>,
    pub qty: i32,
    pub unit: Money,
    pub line: Money,
}

#[derive(Debug, Clone, Serialize)]
pub struct CartView {
    pub id: Uuid,
    pub items: Vec<CartItemView>,
    pub subtotal: Money,
    pub discount: Option<Money>,
    pub code: Option<String>,
    pub shipping_note: String,
    pub total: Money,
}

pub struct PricedLine {
    pub variant: VariantRow,
    pub title: String,
    pub qty: i32,
    pub aud_unit: i64,
    pub unit: i64,
    pub sale: Option<crate::money::SaleRule>,
}

impl PricedLine {
    pub fn discount_line(&self) -> Line {
        Line {
            product_id: self.variant.product_id,
            aud_unit: self.aud_unit,
            unit: self.unit,
            qty: self.qty,
            on_sale: self.sale.is_some() || self.variant.compare_at.is_some_and(|c| c > self.variant.price),
            code_blocked: self.sale.as_ref().is_some_and(|s| s.block_codes),
        }
    }
}

pub struct PricedCart {
    pub view: CartView,
    pub lines: Vec<PricedLine>,
    pub discount: Option<(DiscountRow, Applied)>,
    pub pricing: Pricing,
    pub org_id: Option<Uuid>,
    pub subtotal_aud: i64,
}

/// Price a set of (variant, qty) for a buyer. Shared by web cart and ACP sessions.
pub async fn price_lines(
    db: &PgPool,
    items: &[(Uuid, Uuid, i32)], // (item_id, variant_id, qty)
    currency: &str,
    org_id: Option<Uuid>,
) -> AppResult<(Vec<(Uuid, PricedLine, CartItemView)>, Pricing)> {
    let mut pricing = Pricing::load(db, currency, org_id).await?;
    let ids: Vec<Uuid> = items.iter().map(|i| i.1).collect();
    let variants = catalog::variant_rows(db, &ids).await?;
    pricing.preload(db, &ids).await?;
    let pids: Vec<Uuid> = variants.iter().map(|v| v.product_id).collect();
    let products: Vec<(Uuid, String, String, Option<String>, Option<String>, Option<i32>, Option<i32>)> =
        sqlx::query_as(
            "SELECT p.id, p.slug, p.title, i.url, i.alt, i.width, i.height FROM products p
             LEFT JOIN LATERAL (SELECT url, alt, width, height FROM product_images WHERE product_id = p.id ORDER BY position LIMIT 1) i ON true
             WHERE p.id = ANY($1) AND p.status = 'active'",
        )
        .bind(&pids)
        .fetch_all(db)
        .await?;

    let mut out = vec![];
    for (item_id, vid, qty) in items {
        let Some(v) = variants.iter().find(|v| v.id == *vid) else { continue };
        // Draft/archived products are never priced (S1): bulk grid, reorder and stale carts can't buy them.
        let Some(p) = products.iter().find(|p| p.0 == v.product_id) else { continue };
        let (unit, _) = pricing.variant(v);
        let line = Money::new(unit.amount * *qty as i64, currency);
        let image = match (&p.3, &p.4, p.5, p.6) {
            (Some(url), Some(alt), Some(w), Some(h)) => {
                Some(Image { url: url.clone(), alt: alt.clone(), width: w, height: h, srcset: None, colour: None })
            }
            _ => None,
        };
        let view = CartItemView {
            id: *item_id,
            variant_id: v.id,
            product_slug: p.1.clone(),
            title: p.2.clone(),
            options: v.options.clone(),
            image,
            qty: *qty,
            unit: unit.clone(),
            line,
        };
        let pl = PricedLine {
            variant: v.clone(),
            title: p.2.clone(),
            qty: *qty,
            aud_unit: pricing.aud_unit(v),
            unit: unit.amount,
            sale: pricing.sale_of(v),
        };
        out.push((*item_id, pl, view));
    }
    Ok((out, pricing))
}

pub async fn price_cart(
    db: &PgPool,
    cart_id: Uuid,
    currency: &str,
    customer: Option<&Customer>,
) -> AppResult<PricedCart> {
    let org_id = crate::auth::approved_org(db, customer).await?;
    let (discount_id,): (Option<Uuid>,) = sqlx::query_as("SELECT discount_id FROM carts WHERE id = $1")
        .bind(cart_id)
        .fetch_one(db)
        .await?;
    let items: Vec<(Uuid, Uuid, i32)> =
        sqlx::query_as("SELECT id, variant_id, qty FROM cart_items WHERE cart_id = $1 ORDER BY id")
            .bind(cart_id)
            .fetch_all(db)
            .await?;
    let (priced, pricing) = price_lines(db, &items, currency, org_id).await?;

    let subtotal: i64 = priced.iter().map(|(_, l, _)| l.unit * l.qty as i64).sum();
    let subtotal_aud: i64 = priced.iter().map(|(_, l, _)| l.aud_unit * l.qty as i64).sum();
    let mut discount = None;
    if let Some(did) = discount_id {
        let row: Option<DiscountRow> = sqlx::query_as(&format!(
            "SELECT {} FROM discount_codes WHERE id = $1",
            discounts::DISCOUNT_COLS
        ))
        .bind(did)
        .fetch_optional(db)
        .await?;
        if let Some(d) = row {
            let lines: Vec<Line> = priced.iter().map(|(_, l, _)| l.discount_line()).collect();
            let buyer = Buyer {
                customer_id: customer.map(|c| c.id),
                email: customer.map(|c| c.email.as_str()),
                is_operator: org_id.is_some(),
            };
            match discounts::evaluate(db, &d, &lines, &buyer, &pricing.fx, currency).await {
                Ok(a) => discount = Some((d, a)),
                Err(_) => {
                    // Code no longer valid for this cart (items removed, expired…) → detach.
                    sqlx::query("UPDATE carts SET discount_id = NULL WHERE id = $1").bind(cart_id).execute(db).await?;
                }
            }
        }
    }

    let ship = settings::shipping(db).await?;
    let free_shipping_code = discount.as_ref().is_some_and(|(_, a)| a.free_shipping);
    let shipping_note = if org_id.is_some() {
        "Operator shipping rates apply".to_string()
    } else if free_shipping_code || subtotal_aud >= ship.free_threshold {
        "Free standard shipping".to_string()
    } else {
        let remaining = pricing.fx.convert_raw(ship.free_threshold - subtotal_aud, currency);
        format!("{} away from free shipping", crate::money::format(remaining, currency))
    };
    let disc_amount = discount.as_ref().map(|(_, a)| a.amount).unwrap_or(0);
    let view = CartView {
        id: cart_id,
        items: priced.iter().map(|(_, _, v)| v.clone()).collect(),
        subtotal: Money::new(subtotal, currency),
        discount: discount.as_ref().filter(|(_, a)| a.amount > 0).map(|(_, a)| Money::new(a.amount, currency)),
        code: discount.as_ref().map(|(d, _)| d.code.clone()),
        shipping_note,
        total: Money::new(subtotal - disc_amount, currency),
    };
    Ok(PricedCart {
        view,
        lines: priced.into_iter().map(|(_, l, _)| l).collect(),
        discount,
        pricing,
        org_id,
        subtotal_aud,
    })
}
