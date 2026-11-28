//! Defaults (always) + demo catalogue/content (SEED=1 on an empty DB).

use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

use crate::settings;

/// Settings + FX fallbacks so a fresh deploy works before the first FX refresh.
pub async fn defaults(db: &PgPool) -> anyhow::Result<()> {
    for (k, v) in settings::defaults() {
        sqlx::query("INSERT INTO settings (key, value) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(k).bind(v).execute(db).await?;
    }
    let fx = [
        ("NZD", 1.09), ("JPY", 98.0), ("SGD", 0.87), ("HKD", 5.05), ("KRW", 905.0),
        ("EUR", 0.60), ("USD", 0.65), ("CAD", 0.90), ("GBP", 0.51),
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
            collections: &["coastal-essentials"],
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
            collections: &["offshore", "coastal-essentials"],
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
            collections: &["offshore"],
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
            collections: &["coastal-essentials"],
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
            collections: &["coastal-essentials"],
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
            collections: &["offshore"],
        },
    ]
}

pub async fn demo(db: &PgPool) -> anyhow::Result<()> {
    let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM products").fetch_one(db).await?;
    if count > 0 {
        return Ok(());
    }
    tracing::info!("seeding demo catalogue");
    let mut tx = db.begin().await?;

    let mut coll_ids = std::collections::HashMap::new();
    for (i, (slug, title, desc, img)) in [
        ("coastal-essentials", "Coastal Essentials", "Light, quick-dry pieces for sun, salt and the long way home.", P1),
        ("offshore", "Offshore", "Technical sun protection and kit for days beyond the bar.", P3),
    ]
    .into_iter()
    .enumerate()
    {
        let hero = json!({"url": img.0, "alt": img.1, "width": img.2, "height": img.3, "srcset": null});
        let (id,): (Uuid,) = sqlx::query_as("INSERT INTO collections (slug, title, description, hero, sort) VALUES ($1,$2,$3,$4,$5) RETURNING id")
            .bind(slug)
            .bind(title)
            .bind(desc)
            .bind(hero)
            .bind(i as i32)
            .fetch_one(&mut *tx)
            .await?;
        coll_ids.insert(slug, id);
    }

    for (pi, p) in products().into_iter().enumerate() {
        let (pid,): (Uuid,) = sqlx::query_as(
            "INSERT INTO products (slug, title, subtitle, description_html, specs, status, featured, badges, sort)
             VALUES ($1,$2,$3,$4,$5,'active',$6,$7,$8) RETURNING id",
        )
        .bind(p.slug)
        .bind(p.title)
        .bind(p.subtitle)
        .bind(p.desc)
        .bind(&p.specs)
        .bind(p.featured)
        .bind(p.badges.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .bind(pi as i32)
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
                sqlx::query(
                    "INSERT INTO variants (product_id, sku, options, price, compare_at, stock, position) VALUES ($1,$2,$3,$4,$5,$6,$7)",
                )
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
        for (i, im) in p.images.iter().enumerate() {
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
        for c in p.collections {
            sqlx::query("INSERT INTO collection_products (collection_id, product_id, position) VALUES ($1,$2,$3)")
                .bind(coll_ids[c])
                .bind(pid)
                .bind(pi as i32)
                .execute(&mut *tx)
                .await?;
        }
    }

    // Opening stock + demo landed costs (~38 % of retail) so finance/loss-check have data.
    sqlx::query("INSERT INTO stock_movements (variant_id, qty, reason, ref_type, actor) SELECT id, stock, 'initial', 'seed', 'seed' FROM variants WHERE stock <> 0")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO variant_costs (variant_id, avg_cost_aud) SELECT id, price * 38 / 100 FROM variants ON CONFLICT DO NOTHING")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO ledger_entries (account, debit, credit, source_type, source_id, memo)
         SELECT 'inventory', sum(stock * price * 38 / 100), 0, 'opening', 'seed', 'Opening stock' FROM variants
         UNION ALL SELECT 'bank', 0, sum(stock * price * 38 / 100), 'opening', 'seed', 'Opening stock' FROM variants",
    )
    .execute(&mut *tx)
    .await?;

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
        ("terms", "Terms Of Service", "<p>Placeholder terms — replace before launch.</p>"),
        ("faq", "FAQ", "<h2>Do You Ship Overseas?</h2><p>Not yet. Contact us for international orders.</p><h2>Can I Use Two Codes?</h2><p>One code per order.</p>"),
    ] {
        sqlx::query("INSERT INTO pages (slug, title, body_html) VALUES ($1,$2,$3)").bind(slug).bind(title).bind(body).execute(&mut *tx).await?;
    }

    tx.commit().await?;
    Ok(())
}
