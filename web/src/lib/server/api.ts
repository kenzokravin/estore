import { env } from '$env/dynamic/private';
import { dev } from '$app/environment';
import { error, type RequestEvent } from '@sveltejs/kit';
import { fallback } from '$lib/fallback';
import type {
	Collection,
	CollectionRef,
	List,
	Page,
	Post,
	PostSummary,
	Product,
	ProductSummary,
	PublicSettings,
	ActiveSale
} from '$lib/types';

const base = () => env.API_URL ?? 'http://localhost:8080';

class Offline extends Error {}
let warned = false;

/** Server-side api client bound to the request (forwards cookies + currency). */
export function api(event: Pick<RequestEvent, 'fetch' | 'request' | 'locals'>) {
	const cur = event.locals.currency;

	async function get<T>(path: string, params: Record<string, string | undefined> = {}): Promise<T | null> {
		const q = new URLSearchParams({ currency: cur });
		for (const [k, v] of Object.entries(params)) if (v) q.set(k, v);
		let res: Response;
		try {
			res = await event.fetch(`${base()}${path}?${q}`, {
				headers: { cookie: event.request.headers.get('cookie') ?? '', accept: 'application/json' },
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
		products: (p: { collection?: string; featured?: boolean; on_sale?: boolean; q?: string; sort?: string; page?: string } = {}) => {
			const params = { ...p, featured: p.featured ? 'true' : undefined, on_sale: p.on_sale ? 'true' : undefined };
			return withFallback<List<ProductSummary>>(
				() => get('/api/products', params),
				() => fallback.products(cur, new URLSearchParams(Object.entries(params).filter(([, v]) => v) as [string, string][]))
			).then((r) => r ?? { items: [], total: 0 });
		},
		product: (slug: string) => withFallback<Product>(() => get(`/api/products/${encodeURIComponent(slug)}`), () => fallback.product(slug, cur)),
		collections: () =>
			withFallback<{ items: CollectionRef[] }>(() => get('/api/collections'), () => fallback.collections()).then((r) => r ?? { items: [] }),
		collection: (slug: string) =>
			withFallback<Collection>(() => get(`/api/collections/${encodeURIComponent(slug)}`), () => fallback.collection(slug, cur)),
		posts: (p: { page?: string; tag?: string } = {}) =>
			withFallback<List<PostSummary>>(() => get('/api/posts', p), () => fallback.posts()).then((r) => r ?? { items: [], total: 0 }),
		post: (slug: string) => withFallback<Post>(() => get(`/api/posts/${encodeURIComponent(slug)}`), () => fallback.post(slug)),
		page: (slug: string) => withFallback<Page>(() => get(`/api/pages/${encodeURIComponent(slug)}`), () => fallback.page(slug)),
		// Offline: a live demo sale only in dev, never fake a sale in production.
		activeSale: () =>
			withFallback<ActiveSale>(() => get('/api/sales/active'), () => (dev ? fallback.activeSale() : null)).then(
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
	event: Pick<RequestEvent, 'fetch' | 'request'>,
	path: string
): Promise<{ data: T | null; status: number; offline: boolean }> {
	try {
		const res = await event.fetch(`${base()}${path}`, {
			headers: { cookie: event.request.headers.get('cookie') ?? '', accept: 'application/json' },
			signal: AbortSignal.timeout(4000)
		});
		if (!res.ok) return { data: null, status: res.status, offline: false };
		return { data: (await res.json()) as T, status: res.status, offline: false };
	} catch {
		return { data: null, status: 0, offline: true };
	}
}
