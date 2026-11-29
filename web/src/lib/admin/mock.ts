// Mock admin data — used only when the api is unreachable (dev demo mode).
import { ApiFail } from '$lib/client';
import { adm } from './api';
import type { AuditEntry } from '$lib/types';
import { fallback } from '$lib/fallback';
import { MOCK2, preview } from './mock2';

const aud = (c: number) => ({ amount: c, currency: 'AUD', formatted: `$${(c / 100).toFixed(2)}` });
const ago = (h: number) => new Date(Date.now() - h * 3600_000).toISOString();

const products = [
	{ id: 'p1', slug: 'offshore-fishing-shirt', title: 'Offshore Fishing Shirt', status: 'active', price: aud(8995), stock: 142, variants: 5, featured: true, updated_at: ago(3) },
	{ id: 'p2', slug: 'deck-polo', title: 'Deck Polo', status: 'active', price: aud(6995), stock: 88, variants: 8, featured: true, updated_at: ago(30) },
	{ id: 'p3', slug: 'harbour-shirt', title: 'Harbour Shirt', status: 'active', price: aud(7995), stock: 41, variants: 4, featured: true, updated_at: ago(50) },
	{ id: 'p4', slug: 'tidal-swim-short', title: 'Tidal Swim Short', status: 'active', price: aud(5995), stock: 64, variants: 4, featured: true, updated_at: ago(90) },
	{ id: 'p5', slug: 'roll-top-dry-bag-20l', title: 'Roll-Top Dry Bag', status: 'draft', price: aud(6495), stock: 0, variants: 6, featured: false, updated_at: ago(200) }
];

const product = {
	id: 'p1',
	slug: 'offshore-fishing-shirt',
	title: 'Offshore Fishing Shirt',
	subtitle: 'UPF 50+ · Long Sleeve',
	status: 'active',
	featured: true,
	description_json: null,
	description_html: '<p>Built for long days on open water.</p>',
	specs: [
		{ key: 'Fabric', value: '100% recycled polyester, 140 gsm' },
		{ key: 'Sun Protection', value: 'UPF 50+' }
	],
	options: [
		{ name: 'Size', values: ['S', 'M', 'L'] },
		{ name: 'Colour', values: ['Navy'] }
	],
	variants: ['S', 'M', 'L'].map((s, i) => ({
		id: `v${i}`,
		sku: `SS-OFS-${s}-NAVY`,
		options: { Size: s, Colour: 'Navy' },
		price_aud: 8995,
		compare_at_aud: null,
		stock: 20 + i,
		prices: { NZD: 9995 } as Record<string, number>
	})),
	images: [{ url: '/placeholders/placeholder3.jpg', alt: 'Angler on a boat', width: 3008, height: 2008, srcset: null }],
	collections: ['fishing'],
	seo: { title: '', description: '', og_image: null }
};

const audit: AuditEntry[] = Array.from({ length: 24 }, (_, i) => {
	const kinds = [
		['product.update', 'product', 'p1', { price_aud: 7995, title: 'Offshore Shirt' }, { price_aud: 8995, title: 'Offshore Fishing Shirt' }],
		['discount.create', 'discount', 'd2', null, { code: 'SUMMER15', type: 'percent', value: 15 }],
		['order.ship', 'order', '1042', { status: 'paid' }, { status: 'shipped', tracking: 'AP123456789AU' }],
		['admin.login', 'admin', 'a1', null, null],
		['post.publish', 'post', 'reading-the-water', { status: 'draft' }, { status: 'published' }]
	] as const;
	const k = kinds[i % kinds.length];
	return {
		id: `au${i}`,
		at: ago(i * 5 + 1),
		actor_type: 'admin',
		actor_email: i % 3 ? 'ops@southstar.com.au' : 'owner@southstar.com.au',
		action: k[0],
		entity_type: k[1],
		entity_id: k[2],
		before: k[3] as Record<string, unknown> | null,
		after: k[4] as Record<string, unknown> | null,
		ip: '203.0.113.' + (10 + i)
	};
});

const MOCK: [RegExp, (m: RegExpMatchArray, q: URLSearchParams) => unknown][] = [
	[
		/^\/analytics/,
		() => ({
			totals: { visits: 4821, orders: 132, revenue: aud(1184250), conversion: 0.0274 },
			by_channel: [
				{ channel: 'Organic Search', source: 'google', visits: 1630, orders: 41, revenue: aud(368500) },
				{ channel: 'Instagram', source: 'instagram.com', visits: 1102, orders: 26, revenue: aud(221300) },
				{ channel: 'TikTok', source: 'tiktok.com', visits: 884, orders: 14, revenue: aud(118900) },
				{ channel: 'AI Assistant', source: 'chatgpt.com', visits: 312, orders: 12, revenue: aud(121400) },
				{ channel: 'AI Assistant', source: 'perplexity.ai', visits: 96, orders: 4, revenue: aud(35800) },
				{ channel: 'Agentic', source: 'acp', visits: 0, orders: 6, revenue: aud(53900) },
				{ channel: 'Affiliate', source: 'REEFJACK', visits: 220, orders: 11, revenue: aud(98950) },
				{ channel: 'Newsletter', source: 'email', visits: 341, orders: 13, revenue: aud(114500) },
				{ channel: 'Direct', source: '(direct)', visits: 236, orders: 5, revenue: aud(51000) }
			],
			affiliates: [
				{ code: 'REEFJACK', name: 'Reef Jack', orders: 11, revenue: aud(98950), commission: aud(9895) },
				{ code: 'SALTYSAM', name: 'Salty Sam', orders: 4, revenue: aud(31800), commission: aud(3180) }
			]
		})
	],
	[/^\/products\/[^/?]+/, () => product],
	[/^\/products/, () => ({ items: products, total: products.length })],
	[
		/^\/banners/,
		() => ({
			items: [
				{ id: 'b1', message: 'Free shipping on AU orders over $150', link: '/shipping', bg: '#0A0A0A', animate: false, active: true, position: 0 },
				{ id: 'b2', message: 'SS/26 Offshore drop — now live', link: '/shop', bg: '#FF4F1F', animate: true, active: true, position: 1 }
			]
		})
	],
	[
		/^\/shop-categories/,
		() => ({
			items: [
				{ id: 's1', collection_id: 'c3', slug: 'gear', title: 'Gear', label: 'Bags', image: null, hero: { url: '/placeholders/placeholder3.jpg', alt: 'Gear', width: 800, height: 533, srcset: null }, active: true, position: 0, products: 1 },
				{ id: 's2', collection_id: 'c1', slug: 'fishing', title: 'Fishing', label: null, image: null, hero: null, active: false, position: 1, products: 3 }
			]
		})
	],
	[
		/^\/collections/,
		() => ({
			items: [
				{ id: 'c1', slug: 'fishing', title: 'Fishing', products: 3 },
				{ id: 'c2', slug: 'sailing', title: 'Sailing', products: 4 },
				{ id: 'c3', slug: 'gear', title: 'Gear', products: 1 }
			],
			total: 3
		})
	],
	[
		/^\/posts\/[^/?]+/,
		() => ({ id: 'reading-the-water', slug: 'reading-the-water', title: 'Reading the Water', excerpt: 'Field notes.', body_html: '<p>Most days are won before the motor starts.</p>', body_json: null, cover: null, tags: ['fishing'], author: 'Southstar', status: 'draft', publish_at: null, seo: { title: '', description: '', og_image: null } })
	],
	[
		/^\/posts/,
		(_m, q) => {
			const all = [
				{ id: 'reading-the-water', slug: 'reading-the-water', title: 'Reading the Water', status: 'published', published_at: ago(200) },
				{ id: 'made-for-salt', slug: 'made-for-salt', title: 'Made for Salt', status: 'scheduled', published_at: ago(-48) },
				{ id: 'tide-tables-101', slug: 'tide-tables-101', title: 'Tide Tables 101', status: 'draft', published_at: null },
				{ id: 'winter-range-preview', slug: 'winter-range-preview', title: 'Winter Range Preview', status: 'archived', published_at: ago(24 * 170) }
			];
			const st = q.get('status');
			const items = st ? all.filter((p) => p.status === st) : all;
			const n = (s: string) => all.filter((p) => p.status === s).length;
			return { items, total: items.length, counts: { all: all.length, published: n('published'), draft: n('draft'), archived: n('archived'), scheduled: n('scheduled') } };
		}
	],
	[
		/^\/pages\/([^/?]+)/,
		(m) => {
			const f = fallback.page(m[1]);
			return f ? { ...f, body_json: null, seo: { ...f.seo, og_image: null } } : null;
		}
	],
	[/^\/pages/, () => ({ items: ['about', 'shipping', 'returns', 'privacy', 'terms'].map((s) => ({ id: s, slug: s, title: s[0].toUpperCase() + s.slice(1), updated_at: ago(100) })), total: 5 })],
	[
		/^\/discounts\/[^/?]+/,
		() => ({ id: 'd1', code: 'WELCOME10', kind: 'percent', value: 10, min_spend_aud: null, starts_at: null, ends_at: null, usage_limit: null, per_customer_limit: 1, scope: 'all', product_ids: [], collection_ids: [], first_order_only: true, exclude_sale: false, active: true, uses: 214, source: 'welcome' })
	],
	[
		/^\/discounts/,
		() => ({
			items: [
				{ id: 'd1', code: 'WELCOME10', kind: 'percent', value: 10, uses: 214, usage_limit: null, active: true, ends_at: null, source: 'welcome' },
				{ id: 'd2', code: 'SUMMER15', kind: 'percent', value: 15, uses: 38, usage_limit: 500, active: true, ends_at: ago(-240), source: 'admin' },
				{ id: 'd3', code: 'REEFJACK', kind: 'percent', value: 10, uses: 11, usage_limit: null, active: true, ends_at: null, source: 'affiliate' },
				{ id: 'd4', code: 'FREESHIP', kind: 'free_shipping', value: 0, uses: 77, usage_limit: null, active: false, ends_at: ago(400), source: 'admin' }
			],
			total: 4
		})
	],
	[
		/^\/subscribers/,
		() => ({
			items: Array.from({ length: 8 }, (_, i) => ({ id: `s${i}`, email: `crew${i}@example.com`, status: i % 4 ? 'confirmed' : 'pending', source: ['popup', 'footer', 'home', 'checkout'][i % 4], created_at: ago(i * 30) })),
			total: 1284
		})
	],
	[
		/^\/campaigns\/[^/?]+/,
		() => ({ id: 'cmp1', subject: 'New: Offshore Collection', preheader: 'Built for the salt.', segment: 'all', status: 'draft', send_at: null, blocks: [{ type: 'heading', text: 'The Offshore Collection' }, { type: 'text', text: 'Built for long days on open water.' }, { type: 'image', url: '/placeholders/placeholder3.jpg', alt: 'Offshore' }, { type: 'button', text: 'Shop Now', url: 'https://southstar.com.au/shop' }] })
	],
	[
		/^\/campaigns/,
		() => ({
			items: [
				{ id: 'cmp1', subject: 'New: Offshore Collection', segment: 'all', status: 'draft', sent_at: null, opens: null, clicks: null },
				{ id: 'cmp2', subject: 'Field Notes #4', segment: 'customers', status: 'sent', sent_at: ago(300), opens: 0.46, clicks: 0.081 }
			],
			total: 2
		})
	],
	[
		/^\/orders\/[^/?]+/,
		() => ({ id: '1042', number: '1042', placed_at: ago(5), status: 'paid', email: 'buyer@example.com', channel: 'Instagram', total: aud(17990), items: [{ title: 'Offshore Fishing Shirt', options: { Size: 'M', Colour: 'Navy' }, qty: 2, line: aud(17990), sku: 'SS-OFS-M-NAVY' }], shipping_address: { name: 'Sam Reef', line1: '1 Wharf St', city: 'Cairns', state: 'QLD', postcode: '4870', country: 'AU' }, carrier: null, tracking: null, code: 'WELCOME10', radar_risk_level: 'elevated', radar_risk_score: 67, events: [
			{ at: ago(5), type: 'checkout.completed', data: { session: 'cs_live_a1' }, actor: 'stripe' },
			{ at: ago(4.99), type: 'payment.captured', data: { amount: 17990, charge: 'ch_3Q8xLp' }, actor: 'stripe' },
			{ at: ago(4.98), type: 'email.receipt_sent', data: { to: 'buyer@example.com' }, actor: 'system' },
			{ at: ago(4.9), type: 'radar.review', data: { level: 'elevated', score: 67 }, actor: 'stripe' },
			{ at: ago(1), type: 'note', data: { text: 'Called customer — confirmed address' }, actor: 'ops@southstar.com.au' }
		] })
	],
	[
		/^\/orders/,
		() => ({
			items: Array.from({ length: 8 }, (_, i) => ({ id: String(1042 - i), number: String(1042 - i), placed_at: ago(i * 7 + 1), email: `buyer${i}@example.com`, status: ['paid', 'shipped', 'paid', 'refunded'][i % 4], total: aud(8995 + i * 1000), channel: ['Instagram', 'AI Assistant', 'Organic Search', 'Agentic'][i % 4], radar_risk_level: ['normal', 'normal', 'elevated', 'normal', 'normal', 'highest', 'normal', 'normal'][i] })),
			total: 132
		})
	],
	[
		/^\/settings/,
		() => ({ socials: { instagram: '#', youtube: '#', facebook: '#', tiktok: '#' }, abn: '00 000 000 000', shipping: { standard_aud: 995, express_aud: 1495, free_threshold_aud: 15000, operator_aud: 0 }, welcome_discount_percent: 10, affiliate_default_discount: 10, affiliate_default_commission: 10, refund_auto_approve_max_aud: 15000, refund_repeat_threshold: 3, stripe_fee_pct: 1.75, stripe_fee_fixed_aud: 30, est_shipping_cost_aud: 650, target_margin_pct: 15, low_stock_email: 'ops@southstar.com.au' })
	],
	[
		/^\/audit/,
		(_m, q) => {
			let items = audit;
			const et = q.get('entity_type');
			const eid = q.get('entity_id');
			const act = q.get('action');
			const actor = q.get('actor');
			if (et) items = items.filter((a) => a.entity_type === et);
			if (eid) items = items.filter((a) => a.entity_id === eid);
			if (act) items = items.filter((a) => a.action.includes(act));
			if (actor) items = items.filter((a) => a.actor_email?.includes(actor));
			const page = Number(q.get('page') ?? 1);
			const per = Number(q.get('per_page') ?? 20);
			return { items: items.slice((page - 1) * per, page * per), total: items.length };
		}
	]
];

/** POST in demo mode: only read-like endpoints (previews) have mock answers. */
export async function loadPost<T>(path: string, body: unknown, demo: boolean): Promise<T> {
	try {
		return await adm.post<T>(path, body);
	} catch (e) {
		if (demo && e instanceof ApiFail && (e.status === 0 || e.status >= 500) && path.startsWith('/sales/preview')) return preview(body as { type?: string; value?: number }) as T;
		throw e;
	}
}

/** GET /api/admin{path}; in demo mode, falls back to mock data when the api is unreachable. */
export async function load<T>(path: string, demo: boolean): Promise<T> {
	try {
		return await adm.get<T>(path);
	} catch (e) {
		// Demo mode is dev-only (api unreachable); vite proxy surfaces that as 5xx.
		if (demo && e instanceof ApiFail && (e.status === 0 || e.status >= 500)) {
			const [p, q = ''] = path.split('?');
			for (const [re, fn] of [...MOCK2, ...MOCK]) {
				const m = p.match(re);
				if (m) return fn(m, new URLSearchParams(q)) as T;
			}
		}
		throw e;
	}
}
