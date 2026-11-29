import { env } from '$env/dynamic/private';
import { error, type RequestEvent } from '@sveltejs/kit';
import { fallback } from '$lib/fallback';
import type {
	Collection,
	CollectionRef,
	List,
	Page,
	JournalArchive,
	Post,
	PostQuery,
	PostSummary,
	Product,
	ProductSummary,
	ProductList,
	ProductQuery,
	PublicSettings,
	ActiveSale,
	ShopCategory
} from '$lib/types';

const base = () => env.API_URL ?? 'http://localhost:8080';

/** The shopper's IP for the api's per-IP rate limits (it trusts this only from private-network peers).
 *  Behind Caddy, adapter-node reads it from X-Forwarded-For (ADDRESS_HEADER / XFF_DEPTH). */
function clientIp(event: Pick<RequestEvent, 'getClientAddress'>): Record<string, string> {
	try {
		return { 'x-forwarded-for': event.getClientAddress() };
	} catch {
		return {};
	}
}

class Offline extends Error {}
let warned = false;

/** Server-side api client bound to the request (forwards cookies + currency). */
export function api(event: Pick<RequestEvent, 'fetch' | 'request' | 'locals' | 'getClientAddress'>) {
	const fwd = clientIp(event);
	const cur = event.locals.currency;

	async function get<T>(path: string, params: Record<string, string | undefined> = {}): Promise<T | null> {
		const q = new URLSearchParams({ currency: cur });
		for (const [k, v] of Object.entries(params)) if (v) q.set(k, v);
		let res: Response;
		try {
			res = await event.fetch(`${base()}${path}?${q}`, {
				headers: { cookie: event.request.headers.get('cookie') ?? '', accept: 'application/json', ...fwd },
				signal: AbortSignal.timeout(4000)
			});
		} catch {
			if (!warned) {
				console.warn(`[api] ${base()} unreachable, serving fallback data`);
				warned = true;
			}
			throw new Offline();
		}
		if (res.status === 404) return null;
		if (!res.ok) throw error(res.status >= 500 ? 502 : res.status, `Upstream ${res.status}`);
		return (await res.json()) as T;
	}

	async function withFallback<T>(fn: () => Promise<T | null>, fb: () => T | null): Promise<T | null> {
		try {
			return await fn();
		} catch (e) {
			if (e instanceof Offline) return fb();
			throw e;
		}
	}

	return {
		products: (p: ProductQuery = {}) => {
			const params: Record<string, string | undefined> = {
				...p,
				featured: p.featured ? 'true' : undefined,
				on_sale: p.on_sale ? 'true' : undefined,
				in_stock: p.in_stock ? 'true' : undefined
			};
			return withFallback<ProductList>(
				() => get('/api/products', params),
				() => fallback.products(cur, new URLSearchParams(Object.entries(params).filter(([, v]) => v) as [string, string][]))
			).then((r) => r ?? { items: [], total: 0 });
		},
		recommendations: (slug: string) =>
			withFallback<ProductSummary[]>(
				() => get(`/api/products/${encodeURIComponent(slug)}/recommendations`),
				() => fallback.products(cur, new URLSearchParams()).items.filter((p) => p.slug !== slug).slice(0, 4)
			).then((r) => r ?? []),
		product: (slug: string) => withFallback<Product>(() => get(`/api/products/${encodeURIComponent(slug)}`), () => fallback.product(slug, cur)),
		collections: () =>
			withFallback<{ items: CollectionRef[] }>(() => get('/api/collections'), () => fallback.collections()).then((r) => r ?? { items: [] }),
		popular: () =>
			withFallback<ProductSummary[]>(
				() => get('/api/shop/popular'),
				() => fallback.products(cur, new URLSearchParams({ featured: 'true' })).items
			).then((r) => r ?? []),
		shopCategories: () =>
			withFallback<{ items: ShopCategory[] }>(() => get('/api/shop/categories'), () => fallback.shopCategories()).then(
				(r) => r?.items ?? []
			),
		collection: (slug: string) =>
			withFallback<Collection>(() => get(`/api/collections/${encodeURIComponent(slug)}`), () => fallback.collection(slug, cur)),
		posts: (p: PostQuery = {}) => {
			const params: Record<string, string | undefined> = { ...p, include_archived: p.include_archived ? 'true' : undefined };
			return withFallback<List<PostSummary>>(() => get('/api/posts', params), () => fallback.posts(p)).then((r) => r ?? { items: [], total: 0 });
		},
		postsArchive: () =>
			withFallback<JournalArchive>(() => get('/api/posts/archive'), () => fallback.postsArchive()).then((r) => r ?? { years: [], tags: [] }),
		post: (slug: string) => withFallback<Post>(() => get(`/api/posts/${encodeURIComponent(slug)}`), () => fallback.post(slug)),
		page: (slug: string) => withFallback<Page>(() => get(`/api/pages/${encodeURIComponent(slug)}`), () => fallback.page(slug)),
		// A sale is only ever live when the api says so. Offline → no sale, never a mock one.
		activeSale: () =>
			withFallback<ActiveSale>(() => get('/api/sales/active'), () => null).then(
				(r) => r ?? { live: false, banner_text: null, slug: null, ends_at: null }
			),
		settings: () =>
			withFallback<PublicSettings>(() => get('/api/settings/public'), () => fallback.settings(cur)).then(
				(r) => r ?? fallback.settings(cur)
			)
	};
}

/** Raw passthrough for admin pages: returns parsed JSON or null if offline. */
export async function adminGet<T>(
	event: Pick<RequestEvent, 'fetch' | 'request' | 'getClientAddress'>,
	path: string
): Promise<{ data: T | null; status: number; offline: boolean }> {
	try {
		const res = await event.fetch(`${base()}${path}`, {
			headers: { cookie: event.request.headers.get('cookie') ?? '', accept: 'application/json', ...clientIp(event) },
			signal: AbortSignal.timeout(4000)
		});
		if (!res.ok) return { data: null, status: res.status, offline: false };
		return { data: (await res.json()) as T, status: res.status, offline: false };
	} catch {
		return { data: null, status: 0, offline: true };
	}
}
