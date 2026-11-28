import { api } from '$lib/server/api';
import { SITE } from '$lib/site';
import { monthPath, tagPath } from '$lib/journal';
import type { PostSummary } from '$lib/types';
import type { RequestHandler } from './$types';

// Public, human-facing pages only. /admin and /agent are deliberately excluded.
export const GET: RequestHandler = async (event) => {
	const a = api(event);
	const [products, collections, archive, first] = await Promise.all([
		a.products(),
		a.collections(),
		a.postsArchive(),
		a.posts({ include_archived: true, per_page: '100' })
	]);
	// Archived posts stay indexable (PLAN 61) — walk every page of published + archived.
	const posts: PostSummary[] = [...first.items];
	const pages = Math.min(Math.ceil(first.total / 100), 50);
	const rest = await Promise.all(
		Array.from({ length: Math.max(0, pages - 1) }, (_, i) => a.posts({ include_archived: true, per_page: '100', page: String(i + 2) }))
	);
	for (const r of rest) posts.push(...r.items);
	const fixed = ['/', '/shop', '/sale', '/collections', '/journal', '/journal/archive', '/about', '/operators', '/affiliates', '/contact', '/faq', '/legal/shipping', '/legal/returns', '/legal/privacy', '/legal/terms'];
	const urls: { loc: string; lastmod?: string; img?: string }[] = [
		...fixed.map((p) => ({ loc: p })),
		...collections.items.map((c) => ({ loc: `/collections/${c.slug}` })),
		...products.items.map((p) => ({ loc: `/products/${p.slug}`, img: p.image?.url })),
		...posts.map((p) => ({ loc: `/journal/${p.slug}`, lastmod: p.published_at.slice(0, 10), img: p.cover?.url })),
		...archive.years.flatMap((y) => y.months.map((m) => ({ loc: monthPath(y.year, m.month) }))),
		...archive.tags.map((t) => ({ loc: tagPath(t.tag) }))
	];
	const abs = (u: string) => (u.startsWith('http') ? u : SITE.url + u);
	const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
	const xml =
		'<?xml version="1.0" encoding="UTF-8"?>' +
		'<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:image="http://www.google.com/schemas/sitemap-image/1.1">' +
		urls
			.map(
				(u) =>
					`<url><loc>${esc(abs(u.loc))}</loc>${u.lastmod ? `<lastmod>${u.lastmod}</lastmod>` : ''}${u.img ? `<image:image><image:loc>${esc(abs(u.img))}</image:loc></image:image>` : ''}</url>`
			)
			.join('') +
		'</urlset>';
	return new Response(xml, { headers: { 'content-type': 'application/xml; charset=utf-8', 'cache-control': 'public, max-age=3600' } });
};
