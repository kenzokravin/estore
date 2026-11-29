// Shop/collection filter state lives in the URL (shareable, SSR, back-button friendly).
// Price bounds are major units of the shopper's currency in the URL; the api takes minor units.
import type { ProductQuery } from '$lib/types';

export const SORTS = [
	{ value: '', label: 'Featured' },
	{ value: 'newest', label: 'Newest' },
	{ value: 'price_asc', label: 'Price: Low–High' },
	{ value: 'price_desc', label: 'Price: High–Low' }
] as const;
const SORT_VALUES = new Set<string>(SORTS.map((s) => s.value));

export const GENDER_LABEL: Record<string, string> = { womens: 'Women', mens: 'Men', unisex: 'Unisex', kids: 'Kids' };

export type Filters = {
	collection: string[];
	size: string[];
	colour: string[];
	gender: string[];
	price_min: number | null;
	price_max: number | null;
	in_stock: boolean;
	on_sale: boolean;
	sort: string;
	q: string;
	page: number;
};

const list = (v: string | null) =>
	(v ?? '')
		.split(',')
		.map((s) => s.trim())
		.filter(Boolean)
		.slice(0, 20);
const num = (v: string | null) => {
	const n = Number(v);
	return v && Number.isFinite(n) && n > 0 ? Math.floor(n) : null;
};

export function parseFilters(url: URL): Filters {
	const p = url.searchParams;
	const sort = p.get('sort') ?? '';
	return {
		collection: list(p.get('collection')),
		size: list(p.get('size')),
		colour: list(p.get('colour')),
		gender: list(p.get('gender')).filter((g) => g in GENDER_LABEL),
		price_min: num(p.get('price_min')),
		price_max: num(p.get('price_max')),
		in_stock: p.get('in_stock') === '1' || p.get('in_stock') === 'true',
		on_sale: p.get('on_sale') === '1' || p.get('on_sale') === 'true',
		sort: SORT_VALUES.has(sort) ? sort : '',
		q: (p.get('q') ?? '').trim().slice(0, 100),
		page: Math.min(Math.max(num(p.get('page')) ?? 1, 1), 1000)
	};
}

const minorPerMajor = (currency: string) => (currency === 'JPY' || currency === 'KRW' ? 1 : 100);

export function toApiQuery(f: Filters, currency: string, fixedCollection?: string): ProductQuery {
	const m = minorPerMajor(currency);
	return {
		collection: fixedCollection ?? (f.collection.join(',') || undefined),
		size: f.size.join(',') || undefined,
		colour: f.colour.join(',') || undefined,
		gender: f.gender.join(',') || undefined,
		price_min: f.price_min ? String(f.price_min * m) : undefined,
		price_max: f.price_max ? String(f.price_max * m) : undefined,
		in_stock: f.in_stock,
		on_sale: f.on_sale,
		sort: f.sort || undefined,
		q: f.q || undefined,
		page: f.page > 1 ? String(f.page) : undefined
	};
}

export const activeCount = (f: Filters) =>
	f.collection.length + f.size.length + f.colour.length + f.gender.length + (f.price_min || f.price_max ? 1 : 0) + (f.in_stock ? 1 : 0) + (f.on_sale ? 1 : 0);

/** URL with one param changed; any filter change resets pagination. */
export function withParam(url: URL, key: string, value: string | null): string {
	const u = new URL(url);
	if (value) u.searchParams.set(key, value);
	else u.searchParams.delete(key);
	if (key !== 'page') u.searchParams.delete('page');
	return u.pathname + u.search;
}

/** Toggle one value in a comma-list param. */
export function toggleIn(url: URL, key: string, current: string[], value: string): string {
	const next = current.includes(value) ? current.filter((v) => v !== value) : [...current, value];
	return withParam(url, key, next.join(',') || null);
}

/** Everything except `q` (a search stays a search). */
export function clearAll(url: URL): string {
	const u = new URL(url.pathname, url.origin);
	const q = url.searchParams.get('q');
	if (q) u.searchParams.set('q', q);
	const sort = url.searchParams.get('sort');
	if (sort) u.searchParams.set('sort', sort);
	return u.pathname + u.search;
}
