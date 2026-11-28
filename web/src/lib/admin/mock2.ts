// Phase 2 mock data (sales, finance, inventory, customers, partners, system). Demo mode only.
type Route = [RegExp, (m: RegExpMatchArray, q: URLSearchParams) => unknown];

const ago = (d: number) => new Date(Date.now() - d * 864e5).toISOString();
const seq = <T>(n: number, f: (i: number) => T) => Array.from({ length: n }, (_, i) => f(i));

const VARIANTS = [
	['v1', 'p1', 'Offshore Fishing Shirt', 'S / Navy', 'SS-OFS-S-NAVY', 8995, 2410, 14],
	['v2', 'p1', 'Offshore Fishing Shirt', 'M / Navy', 'SS-OFS-M-NAVY', 8995, 2410, 38],
	['v3', 'p1', 'Offshore Fishing Shirt', 'L / Navy', 'SS-OFS-L-NAVY', 8995, 2410, 41],
	['v4', 'p2', 'Deck Polo', 'M / White', 'SS-DEC-M-WHITE', 6995, 2150, 22],
	['v5', 'p2', 'Deck Polo', 'L / Navy', 'SS-DEC-L-NAVY', 6995, 2150, 3],
	['v6', 'p3', 'Harbour Shirt', 'M / Slate', 'SS-HAR-M-SLATE', 7995, 3890, 9],
	['v7', 'p4', 'Tidal Swim Short', 'M / Star Print', 'SS-TID-M-STAR', 5995, 2780, 64],
	['v8', 'p5', 'Stripe Shirt Dress', '10 / Blue Stripe', 'SS-STR-10-BLUE', 11995, 6900, 18],
	['v9', 'p6', 'Roll-Top Dry Bag', '20L / Ink', 'SS-ROL-20L-INK', 6495, 1820, 120],
	['v10', 'p6', 'Roll-Top Dry Bag', '35L / White', 'SS-ROL-35L-WHITE', 7495, 6100, 44]
] as const;

const variant = (v: (typeof VARIANTS)[number]) => ({ variant_id: v[0], product_id: v[1], product_title: v[2], variant_label: v[3], sku: v[4] });

/** Same formula the api uses (FINANCE.md #24). Kept here so demo numbers are coherent. */
function lossRow(v: (typeof VARIANTS)[number], type: string, value: number) {
	const price = v[5];
	const sale = type === 'percent' ? Math.round((price * (100 - value)) / 100 / 100) * 100 - 5 : type === 'fixed' ? price - value : value;
	const exGst = Math.round(sale / 1.1);
	const fee = Math.round(sale * 0.0175) + 30;
	const ship = 650;
	const margin = exGst - v[6] - fee - ship;
	const pct = (margin / exGst) * 100;
	const worst = margin - Math.round(exGst * 0.15);
	return {
		...variant(v),
		price_aud: price,
		sale_price_aud: sale,
		landed_cost_aud: v[6],
		fee_aud: fee,
		ship_aud: ship,
		margin_aud: margin,
		margin_pct: pct,
		flag: margin < 0 ? 'loss' : pct < 15 ? 'thin' : 'ok',
		worst_case_margin_aud: worst,
		stock: v[7]
	};
}

export function preview(body: { type?: string; value?: number } | null) {
	const t = body?.type ?? 'percent';
	const val = body?.value ?? 20;
	const rows = VARIANTS.map((v) => lossRow(v, t, val));
	const before = VARIANTS.reduce((s, v) => s + (Math.round(v[5] / 1.1) - v[6] - Math.round(v[5] * 0.0175) - 30 - 650) * 8, 0);
	const after = rows.reduce((s, r) => s + r.margin_aud * 11, 0);
	return {
		variants: rows,
		summary: {
			products: new Set(rows.map((r) => r.product_id)).size,
			variants: rows.length,
			loss: rows.filter((r) => r.flag === 'loss').length,
			thin: rows.filter((r) => r.flag === 'thin').length,
			est_margin_before_aud: before,
			est_margin_after_aud: after,
			margin_impact_aud: after - before,
			worst_case_code: 'SUMMER15'
		}
	};
}

const SALES = [
	{ id: 's1', name: 'Black Friday', status: 'live', type: 'percent', value: 20, starts_at: ago(1), ends_at: ago(-3), block_codes: true, banner_text: 'Black Friday — 20% Off Everything. Ends Monday.', template: true, targets_summary: 'Everything', variants: 10 },
	{ id: 's2', name: 'Winter Clearance', status: 'scheduled', type: 'percent', value: 30, starts_at: ago(-14), ends_at: ago(-28), block_codes: false, banner_text: null, template: false, targets_summary: 'Dead stock · 6 variants', variants: 6 },
	{ id: 's3', name: 'Dry Bag Launch', status: 'draft', type: 'fixed', value: 1000, starts_at: null, ends_at: null, block_codes: false, banner_text: 'Launch week: $10 off dry bags', template: false, targets_summary: 'Collection: Gear', variants: 2 },
	{ id: 's4', name: 'EOFY 2026', status: 'ended', type: 'percent', value: 25, starts_at: ago(150), ends_at: ago(140), block_codes: true, banner_text: 'EOFY Sale', template: false, targets_summary: 'Everything', variants: 10 }
];

const pnl = (k: number) => ({
	revenue_ex_gst_aud: Math.round(4825000 * k),
	refunds_aud: Math.round(142000 * k),
	discounts_aud: Math.round(388000 * k),
	net_revenue_aud: Math.round(4295000 * k),
	cogs_aud: Math.round(1546000 * k),
	gross_profit_aud: Math.round(2749000 * k),
	stripe_fees_aud: Math.round(98000 * k),
	shipping_cost_aud: Math.round(286000 * k),
	commission_aud: Math.round(61000 * k),
	contribution_aud: Math.round(2304000 * k),
	expenses: [
		{ category: 'Advertising', amount_aud: Math.round(720000 * k) },
		{ category: 'Software', amount_aud: Math.round(48000 * k) },
		{ category: 'Packaging', amount_aud: Math.round(91000 * k) },
		{ category: 'Wages', amount_aud: Math.round(600000 * k) },
		{ category: 'Rent', amount_aud: Math.round(250000 * k) },
		{ category: 'Professional Services', amount_aud: Math.round(66000 * k) }
	],
	expenses_total_aud: Math.round(1775000 * k),
	net_profit_aud: Math.round(529000 * k)
});

const SEGMENTS = ['Champions', 'Loyal', 'Potential', 'New', 'At Risk', "Can't Lose", 'Lost'];
const CHANNELS = ['Instagram', 'Organic Search', 'TikTok', 'AI Assistant', 'Affiliate', 'Newsletter', 'Direct'];

export const MOCK2: Route[] = [
	// ---------- sales ----------
	[/^\/sales\/smart-picks/, (_m, q) => {
		const kind = q.get('kind') ?? 'low_performers';
		const n = Number(q.get('n') ?? 5);
		const rows = VARIANTS.map((v, i) => ({
			...variant(v),
			stock: v[7],
			units_90d: [31, 44, 40, 18, 2, 6, 12, 1, 0, 3][i],
			sell_through_pct: [42, 54, 49, 45, 40, 40, 16, 5, 0, 6][i],
			days_cover: [40, 78, 92, 110, 135, 135, 480, 1620, null, 1320][i],
			contribution_aud: [61000, 86000, 79000, 21000, 2500, 4100, 7300, -900, 0, 1200][i],
			cash_tied_aud: v[7] * v[6]
		}));
		const sorted =
			kind === 'dead_stock' ? rows.filter((r) => r.units_90d === 0 || r.units_90d <= 1)
			: kind === 'overstock' ? rows.filter((r) => (r.days_cover ?? 9999) > 180).sort((a, b) => (b.days_cover ?? 9999) - (a.days_cover ?? 9999))
			: kind === 'bottom_contribution' ? [...rows].sort((a, b) => a.contribution_aud - b.contribution_aud).slice(0, n)
			: [...rows].sort((a, b) => a.sell_through_pct - b.sell_through_pct).slice(0, n);
		return { items: sorted };
	}],
	[/^\/sales\/([^/?]+)\/report/, () => ({
		revenue_aud: 1843500, units: 214, orders: 141, margin_aud: 512300, margin_pct: 30.6,
		prior_4wk: { revenue_aud: 1120000, units: 118, margin_aud: 436000 }, uplift_pct: 64.6,
		by_day: seq(7, (i) => ({ date: ago(6 - i).slice(0, 10), revenue_aud: [182000, 241000, 310500, 402000, 288000, 236000, 184000][i], units: [21, 28, 37, 46, 33, 27, 22][i] })),
		top: [
			{ product_title: 'Offshore Fishing Shirt', units: 88, revenue_aud: 633600, margin_aud: 211000 },
			{ product_title: 'Deck Polo', units: 51, revenue_aud: 285600, margin_aud: 87000 },
			{ product_title: 'Roll-Top Dry Bag', units: 40, revenue_aud: 207800, margin_aud: 92000 },
			{ product_title: 'Stripe Shirt Dress', units: 12, revenue_aud: 115200, margin_aud: -4200 }
		]
	})],
	[/^\/sales\/([^/?]+)$/, (m) => {
		const s = SALES.find((x) => x.id === m[1]) ?? SALES[2];
		return { ...s, targets: s.targets_summary === 'Everything' ? [{ type: 'all', id: null, label: 'Everything' }] : [{ type: 'collection', id: 'c3', label: 'Gear' }] };
	}],
	[/^\/sales/, (_m, q) => {
		const st = q.get('status');
		const items = st ? SALES.filter((s) => s.status === st) : SALES;
		return { items, total: items.length };
	}],
	// ---------- finance ----------
	[/^\/finance\/pnl/, () => ({
		period: { from: ago(30).slice(0, 10), to: ago(0).slice(0, 10) },
		prior: { from: ago(60).slice(0, 10), to: ago(31).slice(0, 10) },
		current: pnl(1),
		previous: pnl(0.82),
		series: seq(12, (i) => {
			const k = 0.45 + i * 0.06 + (i === 10 ? 0.25 : 0);
			const p = pnl(k);
			return { month: new Date(new Date().getFullYear(), new Date().getMonth() - 11 + i, 1).toISOString().slice(0, 7), net_revenue_aud: p.net_revenue_aud, gross_profit_aud: p.gross_profit_aud, net_profit_aud: Math.round(p.net_profit_aud * (i < 3 ? -0.6 : 1)) };
		})
	})],
	[/^\/finance\/unit-economics/, () => ({
		aov_aud: 11240, units_per_order: 1.62, cogs_per_order_aud: 4050, gross_margin_pct: 64.0, contribution_per_order_aud: 6030,
		ltv_aud: 14800, repeat_rate_pct: 27.5, payback_months: 2.4,
		cac_by_channel: [
			{ channel: 'Instagram', spend_aud: 320000, new_customers: 96, cac_aud: 3333, ltv_cac: 4.4 },
			{ channel: 'TikTok', spend_aud: 210000, new_customers: 52, cac_aud: 4038, ltv_cac: 3.7 },
			{ channel: 'Organic Search', spend_aud: 60000, new_customers: 121, cac_aud: 496, ltv_cac: 29.8 },
			{ channel: 'AI Assistant', spend_aud: 0, new_customers: 34, cac_aud: 0, ltv_cac: null },
			{ channel: 'Affiliate', spend_aud: 61000, new_customers: 28, cac_aud: 2179, ltv_cac: 6.8 },
			{ channel: 'Newsletter', spend_aud: 9000, new_customers: 19, cac_aud: 474, ltv_cac: 31.2 }
		]
	})],
	[/^\/finance\/sku/, () => ({
		items: VARIANTS.map((v, i) => {
			const units = [31, 44, 40, 18, 2, 6, 12, 1, 0, 3][i];
			const rev = Math.round((v[5] / 1.1) * units * 0.92);
			const cogs = v[6] * units;
			const fees = Math.round(rev * 0.03) + units * 30;
			const disc = Math.round(rev * 0.08);
			const gm = rev - cogs;
			const cm = gm - fees - units * 650;
			return { ...variant(v), units, net_revenue_aud: rev, cogs_aud: cogs, fees_aud: fees, discounts_aud: disc, gross_margin_aud: gm, gross_margin_pct: rev ? (gm / rev) * 100 : 0, contribution_aud: cm, contribution_pct: rev ? (cm / rev) * 100 : 0 };
		})
	})],
	[/^\/finance\/gst/, (_m, q) => ({
		quarter: q.get('quarter') ?? '2026-Q4', from: '2026-10-01', to: '2026-12-31',
		g1_aud: 5307500, a1_aud: 482500, b1_aud: 131200, net_payable_aud: 351300,
		lines: seq(12, (i) => ({ date: ago(i * 3).slice(0, 10), type: i % 4 === 3 ? 'expense' : i % 5 === 4 ? 'refund' : 'sale', ref: i % 4 === 3 ? `EXP-${200 + i}` : `#${1042 - i}`, amount_aud: [11990, 8995, 21980, 7200, 13985][i % 5] * (i % 5 === 4 ? -1 : 1), gst_aud: Math.round([11990, 8995, 21980, 7200, 13985][i % 5] / 11) * (i % 5 === 4 ? -1 : 1) }))
	})],
	[/^\/finance\/reconciliation/, () => ({
		summary: { orders: 141, charges: 142, matched: 138, missing_charge: 1, missing_order: 2, amount_mismatch: 1, refunds_unlinked: 1 },
		issues: [
			{ kind: 'missing_order', order_number: null, charge_id: 'ch_3Q8xLp', order_aud: null, charge_aud: 8995, at: ago(2) },
			{ kind: 'missing_order', order_number: null, charge_id: 'ch_3Q7aZk', order_aud: null, charge_aud: 13990, at: ago(5) },
			{ kind: 'missing_charge', order_number: '1031', charge_id: null, order_aud: 6995, charge_aud: null, at: ago(6) },
			{ kind: 'amount_mismatch', order_number: '1027', charge_id: 'ch_3Q5mNb', order_aud: 17990, charge_aud: 16990, at: ago(9) },
			{ kind: 'refund_unlinked', order_number: null, charge_id: 're_3Q4tYu', order_aud: null, charge_aud: -4500, at: ago(11) }
		],
		payouts: seq(5, (i) => ({ id: `po_${9 - i}A2k`, amount_aud: [412300, 388100, 501200, 276400, 330900][i], arrival_date: ago(i * 7 + 2).slice(0, 10), status: i === 0 ? 'in_transit' : 'paid', txn_count: [38, 35, 44, 26, 31][i] }))
	})],
	[/^\/finance\/payouts\/([^/?]+)/, (m) => ({
		id: m[1], amount_aud: 412300, arrival_date: ago(2).slice(0, 10), status: 'in_transit',
		txns: seq(8, (i) => ({ id: `txn_${i}Hk2`, type: i === 5 ? 'refund' : 'charge', amount_aud: i === 5 ? -8995 : [11990, 8995, 21980, 7200, 13985][i % 5], fee_aud: i === 5 ? 0 : 240 + i * 11, net_aud: i === 5 ? -8995 : [11990, 8995, 21980, 7200, 13985][i % 5] - (240 + i * 11), order_number: String(1042 - i), created: ago(i * 0.4 + 3) }))
	})],
	[/^\/finance\/disputes/, () => ({
		items: [
			{ id: 'dp_1QxA', order_number: '1019', amount_aud: 17990, reason: 'product_not_received', status: 'needs_response', evidence_due_by: ago(-3), created: ago(4) },
			{ id: 'dp_1QwB', order_number: '0988', amount_aud: 8995, reason: 'fraudulent', status: 'under_review', evidence_due_by: ago(2), created: ago(12) },
			{ id: 'dp_1QvC', order_number: '0951', amount_aud: 6995, reason: 'duplicate', status: 'won', evidence_due_by: ago(20), created: ago(31) }
		]
	})],
	[/^\/expense-categories/, () => ({ items: ['Advertising', 'Shipping', 'Packaging', 'Software', 'Fees', 'Wages', 'Rent', 'Samples', 'Professional Services', 'Other'] })],
	[/^\/expenses/, () => {
		const items = [
			{ id: 'e1', date: ago(2).slice(0, 10), supplier: 'Meta Platforms', category: 'Advertising', description: 'Instagram — Black Friday', amount_aud: 220000, gst_aud: 20000, gst_claimable: true, channel: 'Instagram', receipt_url: '#', recurring: null },
			{ id: 'e2', date: ago(3).slice(0, 10), supplier: 'TikTok', category: 'Advertising', description: 'Spark Ads', amount_aud: 110000, gst_aud: 10000, gst_claimable: true, channel: 'TikTok', receipt_url: null, recurring: null },
			{ id: 'e3', date: ago(8).slice(0, 10), supplier: 'Amazon Web Services', category: 'Software', description: 'Lightsail + SES', amount_aud: 4800, gst_aud: 436, gst_claimable: true, channel: null, receipt_url: '#', recurring: 'monthly' },
			{ id: 'e4', date: ago(10).slice(0, 10), supplier: 'noissue', category: 'Packaging', description: 'Compostable mailers ×2000', amount_aud: 91000, gst_aud: 8273, gst_claimable: true, channel: null, receipt_url: '#', recurring: null },
			{ id: 'e5', date: ago(14).slice(0, 10), supplier: 'Harbour Studio', category: 'Rent', description: 'Studio rent', amount_aud: 250000, gst_aud: 22727, gst_claimable: true, channel: null, receipt_url: null, recurring: 'monthly' }
		];
		return { items, total: items.length, sum_aud: items.reduce((s, e) => s + e.amount_aud, 0) };
	}],
	// ---------- inventory ----------
	[/^\/inventory\/movements/, () => ({
		items: seq(14, (i) => {
			const v = VARIANTS[i % VARIANTS.length];
			const reason = ['sale', 'sale', 'po_receive', 'return', 'adjust', 'damage', 'count'][i % 7];
			return { id: `m${i}`, at: ago(i * 0.7), sku: v[4], product_title: v[2], variant_label: v[3], qty: reason === 'sale' || reason === 'damage' ? -1 - (i % 3) : reason === 'po_receive' ? 48 : reason === 'count' ? -2 : 1, reason, ref_type: reason === 'sale' ? 'order' : reason === 'po_receive' ? 'po' : null, ref_id: reason === 'sale' ? String(1042 - i) : reason === 'po_receive' ? 'PO-0012' : null, unit_cost_aud: v[6], actor: reason === 'sale' ? 'system' : 'ops@southstar.com.au', note: reason === 'damage' ? 'Water damaged in storage' : null };
		}),
		total: 214
	})],
	[/^\/inventory\/dead-stock/, () => {
		const items = VARIANTS.filter((_, i) => [7, 8, 9].includes(i)).map((v, i) => ({ ...variant(v), stock: v[7], last_sale_at: i === 1 ? null : ago(97 + i * 20), avg_cost_aud: v[6], cash_tied_aud: v[7] * v[6] }));
		return { items, total_cash_aud: items.reduce((s, r) => s + r.cash_tied_aud, 0) };
	}],
	[/^\/inventory/, () => {
		const items = VARIANTS.map((v, i) => {
			const threshold = 10;
			const u30 = [11, 15, 14, 6, 1, 2, 4, 0, 0, 1][i];
			return { ...variant(v), stock: v[7], threshold, avg_cost_aud: v[6], manual_cost_aud: i === 9 ? 6100 : null, value_aud: v[7] * v[6], units_30d: u30, days_cover: u30 ? Math.round((v[7] / u30) * 30) : null, low: v[7] <= threshold };
		});
		return { items, totals: { units: items.reduce((s, r) => s + r.stock, 0), value_aud: items.reduce((s, r) => s + r.value_aud, 0), low_count: items.filter((r) => r.low).length } };
	}],
	[/^\/variants/, (_m, q) => {
		const t = (q.get('q') ?? '').toLowerCase();
		return { items: VARIANTS.filter((v) => !t || v[2].toLowerCase().includes(t) || v[4].toLowerCase().includes(t)).map((v) => ({ variant_id: v[0], sku: v[4], label: v[3], product_title: v[2] })) };
	}],
	[/^\/suppliers/, () => ({
		items: [
			{ id: 'sup1', name: 'Coastline Garments Co.', contact: 'Mei Lin', email: 'orders@coastline.example', currency: 'USD', lead_days: 45 },
			{ id: 'sup2', name: 'DryWorks Ltd', contact: 'Tom Ng', email: 'sales@dryworks.example', currency: 'USD', lead_days: 30 },
			{ id: 'sup3', name: 'Local Print Studio', contact: 'Jess', email: 'hi@lps.example', currency: 'AUD', lead_days: 7 }
		]
	})],
	[/^\/purchase-orders\/([^/?]+)/, (m) => ({
		id: m[1], number: 'PO-0013', supplier_id: 'sup1', supplier_name: 'Coastline Garments Co.', status: 'partial', currency: 'USD', fx_to_aud: 1.53,
		freight: 64000, duty: 31000, other_costs: 5000, ordered_at: ago(40), expected_at: ago(-5), notes: 'Sea freight, Brisbane port',
		items: [
			{ id: 'li1', variant_id: 'v1', sku: 'SS-OFS-S-NAVY', label: 'Offshore Fishing Shirt — S / Navy', qty_ordered: 60, qty_received: 60, unit_cost: 1350 },
			{ id: 'li2', variant_id: 'v2', sku: 'SS-OFS-M-NAVY', label: 'Offshore Fishing Shirt — M / Navy', qty_ordered: 120, qty_received: 72, unit_cost: 1350 },
			{ id: 'li3', variant_id: 'v4', sku: 'SS-DEC-M-WHITE', label: 'Deck Polo — M / White', qty_ordered: 80, qty_received: 0, unit_cost: 1180 }
		]
	})],
	[/^\/purchase-orders/, () => ({
		items: [
			{ id: 'po13', number: 'PO-0013', supplier_name: 'Coastline Garments Co.', status: 'partial', currency: 'USD', total: 427000, ordered_at: ago(40), expected_at: ago(-5) },
			{ id: 'po12', number: 'PO-0012', supplier_name: 'DryWorks Ltd', status: 'received', currency: 'USD', total: 219000, ordered_at: ago(70), expected_at: ago(35) },
			{ id: 'po14', number: 'PO-0014', supplier_name: 'Local Print Studio', status: 'draft', currency: 'AUD', total: 84000, ordered_at: null, expected_at: null }
		]
	})],
	// ---------- customers ----------
	[/^\/customers\/([^/?]+)/, (m) => ({
		id: m[1], email: 'sam.reef@example.com', name: 'Sam Reef', created_at: ago(400),
		orders: seq(6, (i) => ({ number: String(1040 - i * 37), placed_at: ago(i * 60 + 4), status: i === 2 ? 'refunded' : 'shipped', total_aud: [17990, 8995, 6995, 12990, 8995, 5995][i] })),
		ltv_aud: 61960, aov_aud: 10327, first_channel: 'Instagram', last_channel: 'AI Assistant',
		rfm: { r: 5, f: 4, m: 5, segment: 'Champions' },
		newsletter: { status: 'confirmed', since: ago(390) },
		logins: seq(5, (i) => ({ at: ago(i * 9 + 1), ip: `203.0.113.${40 + i}`, ua: i % 2 ? 'Safari · iOS' : 'Chrome · macOS', success: i !== 3 })),
		refunds: [{ order_number: '966', amount_aud: 6995, status: 'processed', at: ago(125) }],
		org: null
	})],
	[/^\/customers/, (_m, q) => {
		const seg = q.get('segment');
		let items = seq(24, (i) => ({ id: `c${i}`, email: `customer${i}@example.com`, name: ['Sam Reef', 'Alex Tide', 'Jordan Swell', 'Casey Bay', 'Riley Shore', 'Morgan Cove'][i % 6] + (i > 5 ? ` ${i}` : ''), orders: [6, 4, 1, 2, 3, 1, 8, 1][i % 8], ltv_aud: [61960, 34100, 8995, 15990, 22400, 6995, 92000, 11990][i % 8], last_order_at: ago([4, 30, 2, 160, 220, 400, 12, 9][i % 8]), first_channel: CHANNELS[i % CHANNELS.length], segment: SEGMENTS[[0, 1, 3, 4, 5, 6, 0, 2][i % 8]], newsletter: i % 3 !== 2 }));
		if (seg) items = items.filter((c) => seg.split(',').includes(c.segment));
		return { items, total: items.length, segments: SEGMENTS.map((s, i) => ({ segment: s, count: [42, 88, 131, 204, 57, 19, 163][i] })) };
	}],
	// ---------- partners ----------
	[/^\/affiliates\/([^/?]+)\/commissions/, () => ({
		items: seq(8, (i) => ({ order_number: String(1040 - i * 3), at: ago(i * 5), amount_aud: [899, 1199, 699, 1799, 899, 599, 1299, 899][i], status: i < 3 ? 'pending' : i === 5 ? 'reversed' : i < 6 ? 'payable' : 'paid' }))
	})],
	[/^\/affiliates/, () => ({
		items: [
			{ id: 'af1', name: 'Reef Jack', email: 'jack@example.com', code: 'REEFJACK', status: 'approved', platform: 'youtube', handle: '@reefjack', discount_pct: 10, commission_pct: 10, clicks: 2210, orders: 41, revenue_aud: 398000, pending_aud: 3600, payable_aud: 9800, paid_aud: 21400 },
			{ id: 'af2', name: 'Salty Sam', email: 'sam@example.com', code: 'SALTYSAM', status: 'approved', platform: 'tiktok', handle: '@saltysam', discount_pct: 10, commission_pct: 12, clicks: 980, orders: 14, revenue_aud: 131800, pending_aud: 1200, payable_aud: 3180, paid_aud: 4100 },
			{ id: 'af3', name: 'Coastal Kayla', email: 'kayla@example.com', code: 'KAYLA', status: 'pending', platform: 'instagram', handle: '@coastalkayla', discount_pct: 10, commission_pct: 10, clicks: 0, orders: 0, revenue_aud: 0, pending_aud: 0, payable_aud: 0, paid_aud: 0 }
		]
	})],
	[/^\/orgs\/([^/?]+)/, (m) => ({
		id: m[1], name: 'Reef Runner Charters', abn: '12 345 678 901', status: 'approved', type: 'charter', contact_email: 'skipper@reefrunner.example', phone: '07 4000 0000', website: 'https://reefrunner.example',
		terms: 'net30', discount_pct: 15, moq: 12,
		members: [{ id: 'om1', email: 'skipper@reefrunner.example', name: 'Dan Skipper', role: 'org_admin' }, { id: 'om2', email: 'crew@reefrunner.example', name: 'Lee Crew', role: 'buyer' }],
		prices: VARIANTS.slice(0, 5).map((v, i) => ({ variant_id: v[0], sku: v[4], label: `${v[2]} — ${v[3]}`, base_aud: v[5], contract_aud: i < 3 ? 6995 : null }))
	})],
	[/^\/orgs/, () => ({
		items: [
			{ id: 'o1', name: 'Reef Runner Charters', abn: '12 345 678 901', status: 'approved', type: 'charter', members: 2, orders: 9, revenue_aud: 812000, terms: 'net30' },
			{ id: 'o2', name: 'Bay Sailing School', abn: '98 765 432 109', status: 'pending', type: 'sailing', members: 1, orders: 0, revenue_aud: 0, terms: 'card' },
			{ id: 'o3', name: 'Whitsunday Tours', abn: '11 222 333 444', status: 'approved', type: 'tour', members: 4, orders: 3, revenue_aud: 264000, terms: 'net14' }
		]
	})],
	[/^\/returns/, () => ({
		auto_approve_max_aud: 15000,
		items: [
			{ id: 'r1', order_id: '1038', order_number: '1038', customer_email: 'buyer4@example.com', amount_aud: 8995, reason: 'Wrong size', status: 'pending', requested_at: ago(1), requested_by: 'customer', needs_approval: false, repeat_flag: false },
			{ id: 'r2', order_id: '1035', order_number: '1035', customer_email: 'buyer7@example.com', amount_aud: 23980, reason: 'Changed mind', status: 'pending', requested_at: ago(2), requested_by: 'customer', needs_approval: true, repeat_flag: true },
			{ id: 'r3', order_id: '1029', order_number: '1029', customer_email: 'buyer2@example.com', amount_aud: 6995, reason: 'Faulty seam', status: 'processed', requested_at: ago(6), requested_by: 'ops@southstar.com.au', needs_approval: false, repeat_flag: false }
		]
	})],
	// ---------- system ----------
	[/^\/webhooks/, () => ({
		items: seq(12, (i) => ({ id: `wh${i}`, provider: i % 5 === 4 ? 'ses' : 'stripe', event_id: `evt_${(9e6 + i * 7919).toString(36)}`, type: ['checkout.session.completed', 'charge.refunded', 'payout.paid', 'charge.dispute.created', 'Bounce'][i % 5], received_at: ago(i * 0.3), processed_at: i === 3 ? null : ago(i * 0.3 - 0.0001), error: i === 3 ? 'order not found for session cs_test_a1' : null, payload: { id: `evt_${i}`, type: ['checkout.session.completed', 'charge.refunded', 'payout.paid', 'charge.dispute.created', 'Bounce'][i % 5], data: { object: { amount: 8995, currency: 'aud' } } } })),
		total: 412
	})],
	[/^\/logins/, () => ({
		items: seq(15, (i) => ({ id: `l${i}`, at: ago(i * 0.5), subject_type: i % 3 ? 'customer' : 'admin', email: i % 3 ? `customer${i}@example.com` : 'owner@southstar.com.au', ip: `203.0.113.${i + 2}`, ua: i % 2 ? 'Safari · iOS 19' : 'Chrome 142 · macOS', success: i % 6 !== 5 })),
		total: 1880
	})]
];
