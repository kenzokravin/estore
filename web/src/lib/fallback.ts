// Offline mock data so the storefront renders without the api. Used only when the api is unreachable.
import { convertNice, money } from './currency';
import { sydneyYM } from './journal';
import type {
	Cart,
	Collection,
	CollectionRef,
	Image,
	JournalArchive,
	Page,
	Post,
	PostQuery,
	PostSummary,
	Product,
	ProductSummary,
	PublicSettings
} from './types';

const img = (n: 1 | 2 | 3, alt: string): Image => {
	const dims = { 1: [800, 533], 2: [800, 600], 3: [3008, 2008] }[n];
	return { url: `/placeholders/placeholder${n}.jpg`, alt, width: dims[0], height: dims[1], srcset: null };
};

type Seed = {
	slug: string;
	title: string;
	subtitle: string;
	aud: number;
	compare?: number;
	images: Image[];
	featured: boolean;
	badges: string[];
	collections: string[];
	options: { name: string; values: string[] }[];
	specs: [string, string][];
	description: string;
};

const SEEDS: Seed[] = [
	{
		slug: 'offshore-fishing-shirt',
		title: 'Offshore Fishing Shirt',
		subtitle: 'UPF 50+ · Long Sleeve',
		aud: 8995,
		images: [img(3, 'Angler on a boat wearing a navy long-sleeve fishing shirt'), img(2, 'Fishing shirt detail on deck')],
		featured: true,
		badges: ['new'],
		collections: ['fishing', 'all'],
		options: [
			{ name: 'Size', values: ['S', 'M', 'L', 'XL', 'XXL'] },
			{ name: 'Colour', values: ['Navy'] }
		],
		specs: [
			['Fabric', '100% recycled polyester, 140 gsm'],
			['Sun Protection', 'UPF 50+'],
			['Fit', 'Relaxed'],
			['Features', 'Vented back yoke, rod-friendly cuffs'],
			['Care', 'Cold wash, line dry']
		],
		description:
			'<p>Built for long days on open water. Quick-dry, breathable fabric with UPF 50+ protection, a vented back and a collar that stands up to the wind.</p>'
	},
	{
		slug: 'deck-polo',
		title: 'Deck Polo',
		subtitle: 'Piqué Cotton',
		aud: 6995,
		images: [img(1, 'Man in a white polo seated on a sailing yacht'), img(3, 'Polo on deck')],
		featured: true,
		badges: [],
		collections: ['sailing', 'all'],
		options: [
			{ name: 'Size', values: ['S', 'M', 'L', 'XL'] },
			{ name: 'Colour', values: ['White', 'Navy'] }
		],
		specs: [
			['Fabric', '100% organic cotton piqué, 220 gsm'],
			['Fit', 'Regular'],
			['Care', 'Cold wash']
		],
		description: '<p>A clean, structured polo that holds its shape from marina to dinner.</p>'
	},
	{
		slug: 'harbour-shirt',
		title: 'Harbour Shirt',
		subtitle: 'Jersey Oxford · Short Sleeve',
		aud: 7995,
		images: [img(2, 'Man in a grey short-sleeve shirt standing at the bow of a sailboat'), img(1, 'Harbour shirt on deck')],
		featured: true,
		badges: [],
		collections: ['sailing', 'all'],
		options: [
			{ name: 'Size', values: ['S', 'M', 'L', 'XL'] },
			{ name: 'Colour', values: ['Slate'] }
		],
		specs: [
			['Fabric', 'Cotton-blend jersey oxford'],
			['Fit', 'Relaxed'],
			['Care', 'Cold wash, line dry']
		],
		description: '<p>Soft as a tee, sharp as a shirt. Made for warm afternoons under sail.</p>'
	},
	{
		slug: 'tidal-swim-short',
		title: 'Tidal Swim Short',
		subtitle: '6" · Quick Dry',
		aud: 5995,
		images: [img(2, 'Printed white and navy swim shorts'), img(3, 'Swim short on the water')],
		featured: true,
		badges: [],
		collections: ['swim', 'all'],
		options: [
			{ name: 'Size', values: ['S', 'M', 'L', 'XL'] },
			{ name: 'Colour', values: ['Star Print'] }
		],
		specs: [
			['Fabric', 'Recycled nylon, quick dry'],
			['Inseam', '6"'],
			['Features', 'Mesh liner, zip back pocket']
		],
		description: '<p>Our star print, made from recycled nylon that dries before you reach the jetty.</p>'
	},
	{
		slug: 'stripe-shirt-dress',
		title: 'Stripe Shirt Dress',
		subtitle: 'Poplin · Tie Waist',
		aud: 11995,
		images: [img(1, 'Woman in a blue striped shirt dress on a yacht'), img(2, 'Dress detail')],
		featured: false,
		badges: ['new'],
		collections: ['sailing', 'all'],
		options: [
			{ name: 'Size', values: ['6', '8', '10', '12', '14'] },
			{ name: 'Colour', values: ['Blue Stripe'] }
		],
		specs: [
			['Fabric', '100% cotton poplin'],
			['Fit', 'Relaxed, tie waist']
		],
		description: '<p>Crisp poplin stripe, cut loose with a tie waist for coastal days.</p>'
	},
	{
		slug: 'roll-top-dry-bag-20l',
		title: 'Roll-Top Dry Bag 20L',
		subtitle: 'IPX6 · 500D TPU',
		aud: 6495,
		images: [img(3, 'Dry bag on a boat'), img(2, 'Dry bag on deck')],
		featured: false,
		badges: ['new'],
		collections: ['gear', 'all'],
		options: [
			{ name: 'Volume', values: ['10L', '20L', '35L'] },
			{ name: 'Colour', values: ['White', 'Ink'] }
		],
		specs: [
			['Material', '500D TPU-coated polyester'],
			['Rating', 'IPX6'],
			['Closure', 'Triple roll-top, side-release buckle']
		],
		description: '<p>Keeps gear dry through spray, rain and the odd dunking.</p>'
	}
];

const COLLECTIONS: Record<string, { title: string; description: string; hero: Image }> = {
	all: { title: 'All Products', description: 'Everything we make.', hero: img(3, 'Open water') },
	fishing: { title: 'Fishing', description: 'Sun-proof technical shirts for long days offshore.', hero: img(3, 'Angler on the water') },
	sailing: { title: 'Sailing', description: 'Clean coastal essentials for life under sail.', hero: img(1, 'On deck of a yacht') },
	swim: { title: 'Swim', description: 'Quick-dry shorts in recycled fabrics.', hero: img(2, 'Sailor at the bow') },
	gear: { title: 'Gear', description: 'Dry bags and essentials that keep up.', hero: img(3, 'Gear on the water') }
};

function cartesian(opts: { name: string; values: string[] }[]): Record<string, string>[] {
	return opts.reduce<Record<string, string>[]>(
		(acc, o) => acc.flatMap((a) => o.values.map((v) => ({ ...a, [o.name]: v }))),
		[{}]
	);
}

function price(aud: number, cur: string) {
	return money(cur === 'AUD' ? aud : convertNice(aud, cur), cur);
}

function toSummary(s: Seed, cur: string): ProductSummary {
	return {
		id: s.slug,
		slug: s.slug,
		title: s.title,
		subtitle: s.subtitle,
		price: price(s.aud, cur),
		compare_at: s.compare ? price(s.compare, cur) : null,
		image: s.images[0] ?? null,
		hover_image: s.images[1] ?? null,
		featured: s.featured,
		badges: s.badges
	};
}

function toProduct(s: Seed, cur: string): Product {
	return {
		...toSummary(s, cur),
		description_html: s.description,
		specs: s.specs.map(([key, value]) => ({ key, value })),
		options: s.options,
		variants: cartesian(s.options).map((o, i) => ({
			id: `${s.slug}-${i}`,
			sku: `SS-${s.slug.slice(0, 3).toUpperCase()}-${Object.values(o).join('-').toUpperCase().replace(/\s+/g, '')}`,
			options: o,
			price: price(s.aud, cur),
			compare_at: s.compare ? price(s.compare, cur) : null,
			in_stock: i % 7 !== 6,
			stock: i % 7 !== 6 ? 12 : 0
		})),
		images: s.images,
		collections: s.collections.map((c) => ({ slug: c, title: COLLECTIONS[c].title })),
		seo: { title: s.title, description: s.description.replace(/<[^>]+>/g, ''), og_image: s.images[0]?.url ?? null }
	};
}

const POSTS: Post[] = [
	{
		slug: 'reading-the-water',
		title: 'Reading the Water',
		excerpt: 'Tide, wind and current: a skipper’s field notes on finding fish before the sounder does.',
		cover: img(3, 'Angler looking over calm water'),
		published_at: '2026-11-20T08:00:00Z',
		tags: ['fishing', 'field notes'],
		author: 'Southstar',
		body_html:
			'<p>Most days are won before the motor starts. We sat down with three skippers to talk tide tables, bait schools and the colour change that tells you where to drop.</p><h2>Start With The Tide</h2><p>Run-out tides push bait to the bar. Be there an hour before the turn.</p><blockquote>“The water tells you everything. You just have to slow down enough to read it.”</blockquote><p>Then work the edges, not the middle.</p>',
		seo: { title: 'Reading the Water', description: 'Field notes on tide, wind and current from three skippers.', og_image: null }
	},
	{
		slug: 'made-for-salt',
		title: 'Made for Salt',
		excerpt: 'Why we chose recycled polyester and UPF 50+ for every technical shirt we make.',
		cover: img(2, 'Sailor at the bow under a white sail'),
		published_at: '2026-11-08T08:00:00Z',
		tags: ['materials'],
		author: 'Southstar',
		body_html: '<p>Salt, sun and spray are hard on fabric. Here is how we test ours.</p>',
		seo: { title: 'Made for Salt', description: 'Our approach to materials.', og_image: null }
	},
	{
		slug: 'a-weekend-on-the-bay',
		title: 'A Weekend on the Bay',
		excerpt: 'Two days, one boat, no plan. A short story in pictures.',
		cover: img(1, 'Two people relaxing on a yacht'),
		published_at: '2026-10-25T08:00:00Z',
		tags: ['stories'],
		author: 'Southstar',
		body_html: '<p>We left the marina at dawn with no plan and a full esky.</p>',
		seo: { title: 'A Weekend on the Bay', description: 'Two days on the water.', og_image: null }
	},
	{
		slug: 'winter-range-preview',
		title: 'Winter Range Preview',
		excerpt: 'A first look at the cold-water layers we were testing last season.',
		cover: img(1, 'Boat at a mooring on a grey morning'),
		published_at: '2026-06-12T22:00:00Z',
		tags: ['gear', 'stories'],
		author: 'Southstar',
		archived: true,
		body_html: '<p>Before the winter range launched we spent a season testing layers on the coldest mornings we could find.</p>',
		seo: { title: 'Winter Range Preview', description: 'A first look at our cold-water layers.', og_image: null }
	}
];

const PAGES: Record<string, Page> = {
	about: {
		slug: 'about',
		title: 'About Southstar',
		body_html:
			'<p>Southstar makes clothing and gear for people who live by the water. We started on the Australian coast with one idea: technical gear should look as good at the ramp as it performs offshore.</p><h2>Built For The Salt</h2><p>Every piece is tested on the water, by skippers, anglers and sailors who work in it daily. Recycled fabrics, UPF 50+ protection and honest construction.</p><h2>Navigate By The Southern Cross</h2><p>Our star is the Southern Cross, the constellation sailors have steered by for centuries. It is a reminder to head somewhere worth going.</p>',
		seo: { title: 'About', description: 'Southstar makes clothing and gear for people who live by the water.' }
	},
	shipping: {
		slug: 'shipping',
		title: 'Shipping',
		body_html:
			'<p>We ship Australia-wide with Australia Post.</p><ul><li>Standard: $9.95, free over $150</li><li>Express: $14.95</li></ul><p>International shipping is coming soon. For international orders, contact us.</p>',
		seo: { title: 'Shipping', description: 'Shipping rates and times.' }
	},
	returns: {
		slug: 'returns',
		title: 'Returns',
		body_html: '<p>Return unworn items within 30 days. Start a return from your account.</p>',
		seo: { title: 'Returns', description: '30-day returns.' }
	},
	privacy: {
		slug: 'privacy',
		title: 'Privacy Policy',
		body_html: '<p>We collect only what we need to fulfil your order and, with consent, send our newsletter.</p>',
		seo: { title: 'Privacy Policy', description: 'How we handle your data.' }
	},
	terms: {
		slug: 'terms',
		title: 'Terms of Service',
		body_html: '<p>Terms of sale for southstar.com.au.</p>',
		seo: { title: 'Terms of Service', description: 'Terms of sale.' }
	}
};

const summary = (p: Post): PostSummary => {
	const { body_html: _b, seo: _s, ...rest } = p;
	return rest;
};

export const fallback = {
	products(cur: string, q: URLSearchParams): { items: ProductSummary[]; total: number } {
		let list = SEEDS;
		const col = q.get('collection');
		if (col) list = list.filter((s) => s.collections.includes(col));
		if (q.get('featured') === 'true') list = list.filter((s) => s.featured);
		if (q.get('on_sale') === 'true') list = list.filter((s) => !!s.compare);
		const term = q.get('q')?.toLowerCase();
		if (term) list = list.filter((s) => s.title.toLowerCase().includes(term));
		const sort = q.get('sort');
		if (sort === 'price_asc') list = [...list].sort((a, b) => a.aud - b.aud);
		if (sort === 'price_desc') list = [...list].sort((a, b) => b.aud - a.aud);
		return { items: list.map((s) => toSummary(s, cur)), total: list.length };
	},
	product(slug: string, cur: string): Product | null {
		const s = SEEDS.find((x) => x.slug === slug);
		return s ? toProduct(s, cur) : null;
	},
	shopCategories(): { items: { slug: string; label: string; image: Image | null }[] } {
		return { items: ['fishing', 'sailing', 'swim', 'gear'].map((slug) => ({ slug, label: COLLECTIONS[slug].title, image: COLLECTIONS[slug].hero })) };
	},
	collections(): { items: CollectionRef[] } {
		return {
			items: Object.entries(COLLECTIONS)
				.filter(([k]) => k !== 'all')
				.map(([slug, c]) => ({ slug, title: c.title, hero: c.hero }))
		};
	},
	collection(slug: string, cur: string): Collection | null {
		const c = COLLECTIONS[slug];
		if (!c) return null;
		return {
			slug,
			title: c.title,
			description: c.description,
			hero: c.hero,
			products: SEEDS.filter((s) => s.collections.includes(slug)).map((s) => toSummary(s, cur))
		};
	},
	posts(q: PostQuery = {}): { items: PostSummary[]; total: number } {
		let list = POSTS.filter((p) => q.include_archived || !p.archived);
		if (q.tag) list = list.filter((p) => p.tags.includes(q.tag!));
		if (q.year) list = list.filter((p) => sydneyYM(p.published_at).year === Number(q.year));
		if (q.month) list = list.filter((p) => sydneyYM(p.published_at).month === Number(q.month));
		const per = Number(q.per_page ?? 12);
		const page = Number(q.page ?? 1);
		return { items: list.slice((page - 1) * per, page * per).map(summary), total: list.length };
	},
	postsArchive(): JournalArchive {
		const years = new Map<number, Map<number, number>>();
		const tags = new Map<string, number>();
		for (const p of POSTS) {
			const { year, month } = sydneyYM(p.published_at);
			const m = years.get(year) ?? new Map<number, number>();
			m.set(month, (m.get(month) ?? 0) + 1);
			years.set(year, m);
			for (const t of p.tags) tags.set(t, (tags.get(t) ?? 0) + 1);
		}
		return {
			years: [...years]
				.sort((a, b) => b[0] - a[0])
				.map(([year, m]) => ({
					year,
					count: [...m.values()].reduce((a, b) => a + b, 0),
					months: [...m].sort((a, b) => b[0] - a[0]).map(([month, count]) => ({ month, count }))
				})),
			tags: [...tags].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([tag, count]) => ({ tag, count }))
		};
	},
	post(slug: string): Post | null {
		return POSTS.find((p) => p.slug === slug) ?? null;
	},
	page(slug: string): Page | null {
		return PAGES[slug] ?? null;
	},
	settings(cur: string): PublicSettings {
		return {
			pause: { enabled: false, headline: 'Back Soon', message: '', newsletter: true },
			banners: [],
			socials: { instagram: '#', youtube: '#', facebook: '#', tiktok: '#' },
			abn: '00 000 000 000',
			free_shipping_threshold: price(15000, cur),
			currencies: ['AUD', 'NZD', 'JPY', 'SGD', 'HKD', 'KRW', 'EUR', 'USD', 'CAD', 'GBP', 'THB', 'MYR', 'IDR', 'PHP', 'TWD']
		};
	},
	cart(cur: string): Cart {
		const zero = money(0, cur);
		return { id: 'offline', items: [], subtotal: zero, discount: null, code: null, shipping_note: 'Free shipping over $150', total: zero };
	}
};
