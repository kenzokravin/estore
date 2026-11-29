//! Defaults (always) + demo catalogue/content (SEED=1 on an empty DB).

use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{audit, settings};

/// Settings + FX fallbacks so a fresh deploy works before the first FX refresh.
pub async fn defaults(db: &PgPool) -> anyhow::Result<()> {
    for (k, v) in settings::defaults() {
        sqlx::query("INSERT INTO settings (key, value) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(k).bind(v).execute(db).await?;
    }
    let fx = [
        ("NZD", 1.09), ("JPY", 98.0), ("SGD", 0.87), ("HKD", 5.05), ("KRW", 905.0),
        ("EUR", 0.60), ("USD", 0.65), ("CAD", 0.90), ("GBP", 0.51),
        ("THB", 23.0), ("MYR", 3.05), ("IDR", 10_500.0), ("PHP", 37.5), ("TWD", 21.0),
    ];
    for (c, r) in fx {
        sqlx::query("INSERT INTO fx_rates (currency, rate) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(c).bind(r).execute(db).await?;
    }
    sqlx::query(
        "INSERT INTO discount_codes (code, kind, value, first_order_only, per_customer_limit, source)
         VALUES ('WELCOME10', 'percent', 10, true, 1, 'welcome') ON CONFLICT DO NOTHING",
    )
    .execute(db)
    .await?;
    Ok(())
}

struct Img(&'static str, &'static str, i32, i32);

const P1: Img = Img("/placeholders/placeholder1.jpg", "Two people relaxing on the deck of a yacht in white and striped shirts", 800, 533);
const P2: Img = Img("/placeholders/placeholder2.jpg", "Man standing at the bow of a sailboat in a chambray shirt and printed boardshorts", 800, 600);
const P3: Img = Img("/placeholders/placeholder3.jpg", "Angler with arms outstretched on a boat in a long-sleeve fishing shirt", 3008, 2008);
// Crops of the three placeholders so every demo product has a 5-image gallery.
const P1A: Img = Img("/placeholders/placeholder1-a.jpg", "Man seated on a yacht deck in a white polo and stone chinos", 426, 533);
const P1B: Img = Img("/placeholders/placeholder1-b.jpg", "Woman on a yacht deck in a blue striped shirt dress and sunglasses", 426, 533);
const P1C: Img = Img("/placeholders/placeholder1-c.jpg", "Close-up of a white piqué polo collar and embroidered chest mark", 288, 360);
const P2A: Img = Img("/placeholders/placeholder2-a.jpg", "Man at the bow under sail in a chambray shirt and printed boardshorts", 480, 600);
const P2B: Img = Img("/placeholders/placeholder2-b.jpg", "Close-up of navy and white printed boardshorts", 240, 300);
const P3A: Img = Img("/placeholders/placeholder3-a.jpg", "Back view of an angler in a long-sleeve fishing shirt looking over calm water", 1200, 1500);
const P3B: Img = Img("/placeholders/placeholder3-b.jpg", "Close-up of the printed back panel of a long-sleeve fishing shirt", 792, 990);

/// Demo size charts: (name, data). Shared by the full seed and `upgrade`.
fn size_charts() -> Vec<(&'static str, Value)> {
    vec![
        ("Men's Tops", json!({"unit": "cm", "columns": ["Size", "Chest", "Length", "Sleeve"], "length_columns": [1, 2, 3], "rows": [
            ["S", "96–101", "71", "84"], ["M", "101–106", "73", "86"], ["L", "106–112", "75", "88"],
            ["XL", "112–118", "77", "90"], ["XXL", "118–124", "79", "92"]]})),
        ("Boardshorts", json!({"unit": "cm", "columns": ["Size", "Waist", "Hip", "Outseam"], "length_columns": [1, 2, 3], "rows": [
            ["30", "76", "96", "46"], ["32", "81", "101", "46"], ["34", "86", "106", "46"],
            ["36", "91", "111", "46"], ["38", "96", "116", "46"]]})),
        ("Dry Bags", json!({"unit": "cm", "columns": ["Volume", "Height (Rolled)", "Diameter", "Weight"], "length_columns": [1, 2], "rows": [
            ["20L", "50", "25", "380 g"], ["40L", "62", "32", "520 g"]]})),
    ]
}

const TERMS_TITLE: &str = "Terms & Conditions";
const OLD_TERMS: &str = "<p>Placeholder terms — replace before launch.</p>";
const TERMS: &str = "<p><strong>Placeholder — these terms are a starting template and must be reviewed by a qualified Australian lawyer before launch.</strong></p>\
<p>These terms apply when you use southstar.com.au or buy from Southstar (ABN to be confirmed). By placing an order you agree to them.</p>\
<h2>Australian Consumer Law</h2><p>Our goods come with guarantees that cannot be excluded under the Australian Consumer Law. You are entitled to a replacement or refund for a major failure and compensation for any other reasonably foreseeable loss or damage. You are also entitled to have the goods repaired or replaced if the goods fail to be of acceptable quality and the failure does not amount to a major failure. Nothing in these terms limits those rights.</p>\
<h2>Orders And Pricing</h2><p>All prices are in Australian dollars and include GST unless shown otherwise. Prices shown in other currencies are indicative; you are charged in the currency shown at checkout. An order is accepted when we send a confirmation email. We may cancel an order affected by an obvious pricing error or suspected fraud and will refund you in full.</p>\
<h2>Payment</h2><p>Payments are processed by Stripe. We never see or store your full card details. Buy-now-pay-later options are subject to the provider's own terms.</p>\
<h2>Shipping</h2><p>We currently ship within Australia only. Delivery times are estimates. Risk passes to you on delivery. See our <a href=\"/legal/shipping\">Shipping</a> page for rates.</p>\
<h2>Change-Of-Mind Returns</h2><p>In addition to your rights under the Australian Consumer Law, we accept change-of-mind returns of unworn items with tags within 30 days of delivery. See <a href=\"/legal/returns\">Returns</a>.</p>\
<h2>Discount Codes</h2><p>One code per order. Codes have no cash value, can't be combined, and may be withdrawn at any time.</p>\
<h2>Commercial Accounts</h2><p>Operator accounts, contract pricing and invoice terms are governed by the separate agreement provided on approval.</p>\
<h2>Intellectual Property</h2><p>All content on this site, including the Southstar name, star mark, photography and copy, belongs to Southstar or its licensors.</p>\
<h2>Liability</h2><p>To the extent permitted by law, and subject to your Australian Consumer Law rights, our liability for goods not of a kind ordinarily acquired for personal, domestic or household use is limited to replacing or repairing the goods or paying the cost of doing so.</p>\
<h2>Privacy</h2><p>We handle personal information under our <a href=\"/legal/privacy\">Privacy Policy</a> and the Privacy Act 1988 (Cth).</p>\
<h2>Governing Law</h2><p>These terms are governed by the laws of Victoria, Australia. Contact us at hello@southstar.com.au with any questions.</p>";

/// Five images per demo product.
fn demo_images(slug: &str) -> Vec<Img> {
    match slug {
        "tidewater-polo" => vec![P1, P1A, P1C, P1B, P2A],
        "reefline-sun-shirt" => vec![P3, P3A, P3B, P2, P2A],
        "offshore-fishing-shirt" => vec![P3A, P3, P3B, P1, P2A],
        "breakwater-boardshorts" => vec![P2, P2A, P2B, P1, P3A],
        "harbour-stripe-shirt" => vec![P1B, P1, P1A, P1C, P2],
        "squall-spray-jacket" => vec![P2A, P2, P1A, P3A, P2B],
        _ => vec![P2A, P3, P1, P2B, P3B],
    }
}

fn demo_chart(slug: &str) -> Option<&'static str> {
    match slug {
        "breakwater-boardshorts" => Some("Boardshorts"),
        "drift-dry-bag" => Some("Dry Bags"),
        "tidewater-polo" | "reefline-sun-shirt" | "offshore-fishing-shirt" | "harbour-stripe-shirt" | "squall-spray-jacket" => Some("Men's Tops"),
        _ => None,
    }
}

struct SeedProduct {
    slug: &'static str,
    title: &'static str,
    subtitle: &'static str,
    desc: &'static str,
    specs: Value,
    price: i64,
    compare_at: Option<i64>,
    featured: bool,
    badges: &'static [&'static str],
    options: Vec<(&'static str, Vec<&'static str>)>,
    /// Per-first-option price overrides (e.g. dry bag 40L costs more).
    price_by_first: Option<Vec<i64>>,
    #[allow(dead_code)] // superseded by demo_images (5 per product)
    images: Vec<Img>,
    collections: &'static [&'static str],
}

fn products() -> Vec<SeedProduct> {
    let sizes = vec!["S", "M", "L", "XL", "XXL"];
    vec![
        SeedProduct {
            slug: "tidewater-polo",
            title: "Tidewater Polo",
            subtitle: "Quick-dry piqué polo",
            desc: "<p>A clean, structured polo cut for long days on the water. Recycled piqué dries fast, resists salt staining and keeps its collar shape wash after wash.</p><p>Embroidered star at the chest. Side vents for movement when you're working the deck.</p>",
            specs: json!([{"key":"Fabric","value":"62% recycled polyester, 38% cotton piqué"},{"key":"Weight","value":"210 gsm"},{"key":"UPF","value":"30+"},{"key":"Fit","value":"Regular"},{"key":"Care","value":"Cold wash, line dry"}]),
            price: 8995, compare_at: None, featured: true, badges: &["new"],
            options: vec![("Size", sizes.clone()), ("Colour", vec!["White", "Navy"])],
            price_by_first: None,
            images: vec![P1, P2],
            collections: &["coastal-essentials", "shirts", "sailing"],
        },
        SeedProduct {
            slug: "reefline-sun-shirt",
            title: "Reefline Sun Shirt",
            subtitle: "UPF 50+ hooded long sleeve",
            desc: "<p>Our hardest-working layer. Full UPF 50+ coverage with a fitted hood, thumb loops and a cooling mesh back panel for still, hot afternoons on the flats.</p>",
            specs: json!([{"key":"Fabric","value":"100% recycled polyester, moisture-wicking"},{"key":"UPF","value":"50+ (AS/NZS 4399)"},{"key":"Features","value":"Hood, thumb loops, mesh back vent"},{"key":"Fit","value":"Athletic"},{"key":"Care","value":"Cold wash, line dry"}]),
            price: 10995, compare_at: Some(12995), featured: true, badges: &[],
            options: vec![("Size", sizes.clone()), ("Colour", vec!["Salt", "Ocean"])],
            price_by_first: None,
            images: vec![P3, P2],
            collections: &["offshore", "coastal-essentials", "shirts", "fishing"],
        },
        SeedProduct {
            slug: "offshore-fishing-shirt",
            title: "Offshore Fishing Shirt",
            subtitle: "Vented long sleeve, zip collar",
            desc: "<p>Built for crossing the bar at dawn. A quarter-zip collar blocks wind and sun on the neck, while laser-cut underarm vents dump heat once the fish are on.</p>",
            specs: json!([{"key":"Fabric","value":"Bird's-eye recycled polyester"},{"key":"UPF","value":"50+"},{"key":"Collar","value":"Quarter-zip, YKK"},{"key":"Features","value":"Underarm vents, sunglass loop"},{"key":"Fit","value":"Relaxed"}]),
            price: 9995, compare_at: None, featured: true, badges: &[],
            options: vec![("Size", sizes.clone()), ("Colour", vec!["Navy"])],
            price_by_first: None,
            images: vec![P3],
            collections: &["offshore", "shirts", "fishing"],
        },
        SeedProduct {
            slug: "breakwater-boardshorts",
            title: "Breakwater Boardshorts",
            subtitle: "4-way stretch, 18\" outseam",
            desc: "<p>Boat-to-bar boardshorts with four-way stretch, a zip-secure back pocket and a printed star pattern that hides salt and scuffs.</p>",
            specs: json!([{"key":"Fabric","value":"88% recycled polyester, 12% elastane"},{"key":"Outseam","value":"18 in"},{"key":"Pockets","value":"Zip back pocket, phone-safe"},{"key":"Care","value":"Rinse after salt water"}]),
            price: 7995, compare_at: None, featured: true, badges: &[],
            options: vec![("Size", vec!["30", "32", "34", "36", "38"]), ("Colour", vec!["Star Print"])],
            price_by_first: None,
            images: vec![P2, P1],
            collections: &["coastal-essentials", "sailing"],
        },
        SeedProduct {
            slug: "harbour-stripe-shirt",
            title: "Harbour Stripe Shirt",
            subtitle: "Breathable cotton-linen, relaxed",
            desc: "<p>A light, breezy stripe for marina lunches and long evenings. Cotton-linen blend softens with every wash; tie waist option on the women's cut.</p>",
            specs: json!([{"key":"Fabric","value":"55% linen, 45% organic cotton"},{"key":"Fit","value":"Relaxed"},{"key":"Care","value":"Cold wash, hang dry, warm iron"}]),
            price: 11995, compare_at: None, featured: false, badges: &[],
            options: vec![("Size", sizes.clone()), ("Colour", vec!["Sky Stripe"])],
            price_by_first: None,
            images: vec![P1],
            collections: &["coastal-essentials", "shirts", "sailing"],
        },
        SeedProduct {
            slug: "drift-dry-bag",
            title: "Drift Dry Bag",
            subtitle: "Roll-top, fully welded",
            desc: "<p>A fully welded roll-top dry bag for phones, keys, layers and lunch. Three rolls and a buckle make it waterproof; the shoulder strap and grab handle make it easy to sling aboard.</p>",
            specs: json!([{"key":"Material","value":"500D TPU-coated recycled polyester"},{"key":"Seams","value":"RF-welded"},{"key":"Closure","value":"Roll-top, 3 rolls + side-release buckle"},{"key":"Rating","value":"IPX6 when rolled 3×"},{"key":"Carry","value":"Removable shoulder strap, grab handle"}]),
            price: 5995, compare_at: None, featured: true, badges: &["new"],
            options: vec![("Volume", vec!["20L", "40L"]), ("Colour", vec!["Black", "Signal Orange"])],
            price_by_first: Some(vec![5995, 7995]),
            images: vec![P2],
            collections: &["offshore", "equipment", "gear", "fishing"],
        },
        SeedProduct {
            slug: "squall-spray-jacket",
            title: "Squall Spray Jacket",
            subtitle: "Lightweight 2.5-layer shell",
            desc: "<p>A packable spray shell for the afternoon southerly. Taped seams, a peaked hood that turns with your head and a high collar keep spray off; underarm vents stop it boiling up when you're winching.</p><p>Packs into its own chest pocket, so it lives in the dry bag until the weather turns.</p>",
            specs: json!([{"key":"Fabric","value":"2.5-layer recycled nylon ripstop, 10k/10k"},{"key":"Seams","value":"Fully taped"},{"key":"Hood","value":"Peaked, adjustable, stows in collar"},{"key":"Features","value":"Pit zips, packs into chest pocket"},{"key":"Weight","value":"290 g (M)"},{"key":"Fit","value":"Regular, room for a mid layer"}]),
            price: 18995, compare_at: None, featured: false, badges: &["new"],
            options: vec![("Size", sizes.clone()), ("Colour", vec!["Storm", "Signal Orange"])],
            price_by_first: None,
            images: vec![P2A],
            collections: &["outerwear", "sailing", "fishing", "gear"],
        },
    ]
}

/// Demo collections: (slug, title, description, hero). The footer and mobile menu link to these.
fn collections() -> Vec<(&'static str, &'static str, &'static str, Img)> {
    vec![
        ("coastal-essentials", "Coastal Essentials", "Light, quick-dry pieces for sun, salt and the long way home.", P1),
        ("offshore", "Offshore", "Technical sun protection and kit for days beyond the bar.", P3),
        ("outerwear", "Outerwear", "Spray shells and layers for when the southerly comes through.", P2A),
        ("shirts", "Shirts", "Polos, sun shirts, fishing shirts and stripes, built for salt and sun.", P1A),
        ("fishing", "Fishing", "Vented, UPF 50+ kit for dawn starts and long days on the flats.", P3A),
        ("sailing", "Sailing", "Deck-ready layers that move with you from the helm to the marina.", P2),
        ("equipment", "Equipment", "Dry bags and kit that keep your gear dry aboard.", P2B),
        ("gear", "Gear", "The hardware of a day on the water: shells, bags and the bits in between.", P3B),
    ]
}

/// Google product taxonomy defaults for the demo collections (same as migration 0009).
fn google_category(slug: &str) -> Option<i32> {
    Some(match slug {
        "shirts" => 212,
        "outerwear" => 5598,
        "offshore" => 5322,
        "equipment" => 5181,
        "gear" => 1011,
        "coastal-essentials" | "sailing" | "fishing" => 1604,
        _ => return None,
    })
}

async fn insert_collection(tx: &mut sqlx::PgConnection, slug: &str, title: &str, desc: &str, img: &Img, sort: i32) -> anyhow::Result<Option<Uuid>> {
    let hero = json!({"url": img.0, "alt": img.1, "width": img.2, "height": img.3, "srcset": null});
    let id: Option<(Uuid,)> = sqlx::query_as(
        "INSERT INTO collections (slug, title, description, hero, sort, google_category) VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (slug) DO NOTHING RETURNING id",
    )
    .bind(slug)
    .bind(title)
    .bind(desc)
    .bind(hero)
    .bind(sort)
    .bind(google_category(slug))
    .fetch_optional(&mut *tx)
    .await?;
    Ok(id.map(|r| r.0))
}

/// Opening stock movements, demo landed costs (~38 % of retail) and opening ledger lines for
/// `product` (None = every variant).
async fn opening_stock(tx: &mut sqlx::PgConnection, product: Option<Uuid>) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO stock_movements (variant_id, qty, reason, ref_type, actor)
         SELECT id, stock, 'initial', 'seed', 'seed' FROM variants WHERE stock <> 0 AND ($1::uuid IS NULL OR product_id = $1)",
    )
    .bind(product)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO variant_costs (variant_id, avg_cost_aud)
         SELECT id, price * 38 / 100 FROM variants WHERE ($1::uuid IS NULL OR product_id = $1) ON CONFLICT DO NOTHING",
    )
    .bind(product)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO ledger_entries (account, debit, credit, source_type, source_id, memo)
         SELECT 'inventory', sum(stock * price * 38 / 100), 0, 'opening', 'seed', 'Opening stock' FROM variants WHERE ($1::uuid IS NULL OR product_id = $1)
         UNION ALL
         SELECT 'bank', 0, sum(stock * price * 38 / 100), 'opening', 'seed', 'Opening stock' FROM variants WHERE ($1::uuid IS NULL OR product_id = $1)",
    )
    .bind(product)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

pub async fn demo(db: &PgPool) -> anyhow::Result<()> {
    let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM products").fetch_one(db).await?;
    if count == 0 {
        seed_all(db).await?;
    }
    upgrade(db).await
}

/// Idempotent demo top-up for databases seeded before migration 0005 (SEED=1 only, so dev/demo).
/// Admin-safe: only touches seeded slugs whose data is still untouched demo data —
/// galleries made only of `/placeholders/*` with < 5 images, products with no chart, and the
/// original one-line terms placeholder. Each change is audited as `system`.
async fn upgrade(db: &PgPool) -> anyhow::Result<()> {
    let mut tx = db.begin().await?;
    let mut changed: Vec<String> = Vec::new();
    for (name, data) in size_charts() {
        let r = sqlx::query("INSERT INTO size_charts (name, data) VALUES ($1,$2) ON CONFLICT ((lower(name))) DO NOTHING")
            .bind(name)
            .bind(&data)
            .execute(&mut *tx)
            .await?;
        if r.rows_affected() > 0 {
            changed.push(format!("size_chart:{name}"));
        }
    }
    for p in products() {
        if let Some(chart) = demo_chart(p.slug) {
            let r = sqlx::query(
                "UPDATE products SET size_chart_id = (SELECT id FROM size_charts WHERE lower(name) = lower($2))
                 WHERE slug = $1 AND size_chart_id IS NULL AND size_chart IS NULL",
            )
            .bind(p.slug)
            .bind(chart)
            .execute(&mut *tx)
            .await?;
            if r.rows_affected() > 0 {
                changed.push(format!("chart:{}", p.slug));
            }
        }
        let pid: Option<(Uuid,)> = sqlx::query_as(
            "SELECT p.id FROM products p WHERE p.slug = $1
               AND (SELECT count(*) FROM product_images i WHERE i.product_id = p.id) < 5
               AND NOT EXISTS (SELECT 1 FROM product_images i WHERE i.product_id = p.id AND i.url NOT LIKE '/placeholders/%')",
        )
        .bind(p.slug)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((pid,)) = pid {
            sqlx::query("DELETE FROM product_images WHERE product_id = $1").bind(pid).execute(&mut *tx).await?;
            insert_images(&mut tx, pid, &demo_images(p.slug)).await?;
            changed.push(format!("images:{}", p.slug));
        }
    }
    // Collections the footer / mobile menu link to. Memberships are only added to collections created
    // here, so an admin-curated collection is never touched.
    let (max_sort,): (Option<i32>,) = sqlx::query_as("SELECT max(sort) FROM collections").fetch_one(&mut *tx).await?;
    let seeded = products();
    for (i, (slug, title, desc, img)) in collections().into_iter().enumerate() {
        if let Some(cid) = insert_collection(&mut tx, slug, title, desc, &img, max_sort.unwrap_or(0) + 1 + i as i32).await? {
            let members: Vec<String> = seeded.iter().filter(|p| p.collections.contains(&slug)).map(|p| p.slug.to_string()).collect();
            sqlx::query(
                "INSERT INTO collection_products (collection_id, product_id, position)
                 SELECT $1, p.id, p.sort FROM products p WHERE p.slug = ANY($2) ON CONFLICT DO NOTHING",
            )
            .bind(cid)
            .bind(&members)
            .execute(&mut *tx)
            .await?;
            changed.push(format!("collection:{slug}"));
        }
    }
    // Demo products added after the first seed (e.g. the outerwear jacket), only if the slug is free.
    for (pi, p) in seeded.iter().enumerate() {
        let exists: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM products WHERE slug = $1").bind(p.slug).fetch_optional(&mut *tx).await?;
        if exists.is_none() {
            let pid = insert_product(&mut tx, pi, p).await?;
            opening_stock(&mut tx, Some(pid)).await?;
            changed.push(format!("product:{}", p.slug));
        }
    }
    let r = sqlx::query("UPDATE pages SET title = $1, body_html = $2, updated_at = now() WHERE slug = 'terms' AND body_html = $3")
        .bind(TERMS_TITLE)
        .bind(TERMS)
        .bind(OLD_TERMS)
        .execute(&mut *tx)
        .await?;
    if r.rows_affected() > 0 {
        changed.push("page:terms".into());
    }
    if !changed.is_empty() {
        tracing::info!(?changed, "demo data upgraded");
        audit::record(&mut tx, &audit::AuditCtx::system(), "seed.upgrade", "system", None, None, Some(json!({ "changed": changed }))).await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn insert_images(tx: &mut sqlx::PgConnection, pid: Uuid, imgs: &[Img]) -> anyhow::Result<()> {
    for (i, im) in imgs.iter().enumerate() {
        sqlx::query("INSERT INTO product_images (product_id, url, alt, width, height, position) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(pid)
            .bind(im.0)
            .bind(im.1)
            .bind(im.2)
            .bind(im.3)
            .bind(i as i32)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

/// Product + options + variants + images + collection memberships (charts/collections by name/slug).
async fn insert_product(tx: &mut sqlx::PgConnection, pi: usize, p: &SeedProduct) -> anyhow::Result<Uuid> {
    let (pid,): (Uuid,) = sqlx::query_as(
        "INSERT INTO products (slug, title, subtitle, description_html, specs, status, featured, badges, sort, size_chart_id, gender)
         VALUES ($1,$2,$3,$4,$5,'active',$6,$7,$8,(SELECT id FROM size_charts WHERE lower(name) = lower($9)),
                 CASE $1 WHEN 'tidewater-polo' THEN 'mens' WHEN 'breakwater-boardshorts' THEN 'mens'
                         WHEN 'harbour-stripe-shirt' THEN 'womens' ELSE 'unisex' END) RETURNING id",
    )
    .bind(p.slug)
    .bind(p.title)
    .bind(p.subtitle)
    .bind(p.desc)
    .bind(&p.specs)
    .bind(p.featured)
    .bind(p.badges.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    .bind(pi as i32)
    .bind(demo_chart(p.slug))
    .fetch_one(&mut *tx)
    .await?;
    for (i, (name, vals)) in p.options.iter().enumerate() {
        sqlx::query("INSERT INTO product_options (product_id, name, vals, position) VALUES ($1,$2,$3,$4)")
            .bind(pid)
            .bind(name)
            .bind(vals.iter().map(|s| s.to_string()).collect::<Vec<_>>())
            .bind(i as i32)
            .execute(&mut *tx)
            .await?;
    }
    let (n1, v1) = &p.options[0];
    let (n2, v2) = &p.options[1];
    let mut pos = 0;
    for (i, a) in v1.iter().enumerate() {
        for b in v2 {
            let sku = format!(
                "SS-{}-{}-{}",
                p.slug.split('-').map(|w| w[..1].to_ascii_uppercase()).collect::<String>(),
                a.replace(' ', "").to_ascii_uppercase(),
                b.split(' ').map(|w| w[..1].to_ascii_uppercase()).collect::<String>()
            );
            let price = p.price_by_first.as_ref().map(|v| v[i]).unwrap_or(p.price);
            let compare = p.compare_at.map(|c| c + (price - p.price));
            let stock = 3 + ((pos * 7 + pi * 5) % 23) as i32;
            sqlx::query("INSERT INTO variants (product_id, sku, options, price, compare_at, stock, position) VALUES ($1,$2,$3,$4,$5,$6,$7)")
                .bind(pid)
                .bind(&sku)
                .bind(json!({ *n1: a, *n2: b }))
                .bind(price)
                .bind(compare)
                .bind(stock)
                .bind(pos as i32)
                .execute(&mut *tx)
                .await?;
            pos += 1;
        }
    }
    insert_images(tx, pid, &demo_images(p.slug)).await?;
    for c in p.collections {
        sqlx::query(
            "INSERT INTO collection_products (collection_id, product_id, position)
             SELECT id, $2, $3 FROM collections WHERE slug = $1 ON CONFLICT DO NOTHING",
        )
        .bind(c)
        .bind(pid)
        .bind(pi as i32)
        .execute(&mut *tx)
        .await?;
    }
    Ok(pid)
}

async fn seed_all(db: &PgPool) -> anyhow::Result<()> {
    tracing::info!("seeding demo catalogue");
    let mut tx = db.begin().await?;
    for (name, data) in size_charts() {
        sqlx::query("INSERT INTO size_charts (name, data) VALUES ($1,$2)").bind(name).bind(&data).execute(&mut *tx).await?;
    }
    for (i, (slug, title, desc, img)) in collections().into_iter().enumerate() {
        insert_collection(&mut tx, slug, title, desc, &img, i as i32).await?;
    }
    for (pi, p) in products().iter().enumerate() {
        insert_product(&mut tx, pi, p).await?;
    }
    // Opening stock + demo landed costs so finance/loss-check have data.
    opening_stock(&mut tx, None).await?;

    // JPY override example: a clean ¥ price on the polo.
    sqlx::query(
        "INSERT INTO variant_prices (variant_id, currency, price)
         SELECT v.id, 'JPY', 8800 FROM variants v JOIN products p ON p.id = v.product_id WHERE p.slug = 'tidewater-polo'",
    )
    .execute(&mut *tx)
    .await?;

    let posts = [
        ("reading-the-bar", "Reading the Bar: A Skipper's Primer", "How swell, tide and wind stack up at a river mouth — and when to sit it out.", P3, &["seamanship", "offshore"][..], 21,
         "<p>Every coastal skipper learns to respect the bar. Where a river meets the sea, outgoing tide runs against incoming swell and the sea floor shallows fast — a recipe for steep, breaking waves.</p><h2>Watch Before You Go</h2><p>Spend ten minutes watching sets from a safe vantage. Count the interval between the biggest waves and look for the lull.</p><h2>Time It With The Tide</h2><p>A flood tide flattens a bar; an ebb against a swell stands it up. Plan crossings for the last of the flood where you can.</p><blockquote>When in doubt, don't go out.</blockquote><p>Log your trip with your local marine rescue before you cross, and wear your lifejacket.</p>"),
        ("upf-explained", "UPF Explained: What 50+ Actually Means", "Why fabric construction matters more than colour, and how we test our sun shirts.", P2, &["gear", "sun"][..], 12,
         "<p>UPF (Ultraviolet Protection Factor) measures how much UV passes through fabric. UPF 50+ blocks at least 98% of UV radiation.</p><h2>Construction Over Colour</h2><p>Tight knits and denser yarns block more UV than loose weaves. Wet cotton can lose half its protection; our recycled poly holds its rating wet or dry.</p><h2>Tested To Standard</h2><p>Every Southstar sun shirt is tested to AS/NZS 4399 — the Australian standard for sun-protective clothing.</p>"),
        ("packing-a-dry-bag", "How To Pack A Dry Bag For A Day Offshore", "The three-roll rule, what goes at the bottom, and why you want a bit of air inside.", P1, &["gear", "how-to"][..], 4,
         "<p>A dry bag only works if you close it properly. Here's how we pack ours.</p><h2>Heavy At The Bottom</h2><p>Water, lunch and a spare layer go first. Phone, keys and wallet sit on top where you can reach them.</p><h2>Three Rolls, Then Buckle</h2><p>Push the air out, fold the top over three times minimum, then clip. Leave a little air inside — it helps the bag float if it goes over.</p>"),
    ];
    for (slug, title, excerpt, img, tags, days_ago, body) in posts {
        let cover = json!({"url": img.0, "alt": img.1, "width": img.2, "height": img.3, "srcset": null});
        sqlx::query(
            "INSERT INTO posts (slug, title, excerpt, body_html, cover, tags, author, status, published_at)
             VALUES ($1,$2,$3,$4,$5,$6,'Southstar Crew','published', now() - make_interval(days => $7))",
        )
        .bind(slug)
        .bind(title)
        .bind(excerpt)
        .bind(body)
        .bind(cover)
        .bind(tags.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .bind(days_ago)
        .execute(&mut *tx)
        .await?;
    }

    let about = "<p>Southstar started on the water — on charter decks, tinnies and long passages along the Australian coast. We wanted clothes that handled salt, sun and hard use, then still looked right ashore.</p>\
<h2>Built For The Salt</h2><p>Every piece is designed around a real day on the water: UPF ratings you can trust, fabrics that dry fast, and details that work with a rod or a rope in hand.</p>\
<h2>Made To Last</h2><p>We use recycled fibres wherever performance allows, and we'd rather you wear one shirt for ten seasons than buy ten shirts.</p>\
<h2>For Crews Too</h2><p>Charter, tour and fishing operators can open a commercial account for contract pricing and bulk ordering.</p>";
    sqlx::query("INSERT INTO pages (slug, title, body_html, seo_description) VALUES ('about','About Southstar',$1,$2)")
        .bind(about)
        .bind("Southstar makes coastal and marine apparel in Australia — UPF 50+ sun shirts, fishing shirts, polos and dry bags built for salt and sun.")
        .execute(&mut *tx)
        .await?;
    for (slug, title, body) in [
        ("shipping", "Shipping", "<p>We ship Australia-wide with Australia Post. Standard (2–7 business days) is $9.95, free on orders over $150. Express (1–3 business days) is $14.95.</p><p>International shipping is coming — contact us for international orders.</p>"),
        ("returns", "Returns", "<p>Returns are accepted within 30 days of purchase for unworn items with tags. Request a return from your account; once approved and received we refund to your original payment method.</p>"),
        ("privacy", "Privacy Policy", "<p>Placeholder privacy policy — replace before launch.</p>"),
        ("terms", TERMS_TITLE, TERMS),
        ("faq", "FAQ", "<h2>Do You Ship Overseas?</h2><p>Not yet. Contact us for international orders.</p><h2>Can I Use Two Codes?</h2><p>One code per order.</p>"),
    ] {
        sqlx::query("INSERT INTO pages (slug, title, body_html) VALUES ($1,$2,$3)").bind(slug).bind(title).bind(body).execute(&mut *tx).await?;
    }

    tx.commit().await?;
    Ok(())
}
