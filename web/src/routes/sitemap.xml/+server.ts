import { api } from '$lib/server/api';
import { SITE } from '$lib/site';
import type { RequestHandler } from './$types';

// Public, human-facing pages only. /admin and /agent are deliberately excluded.
export const GET: RequestHandler = async (event) => {
	const a = api(event);
	const [products, collections, posts] = await Promise.all([a.products(), a.collections(), a.posts()]);
	const fixed = ['/', '/shop', '/sale', '/collections', '/journal', '/about', '/operators', '/affiliates', '/contact', '/faq', '/legal/shipping', '/legal/returns', '/legal/privacy', '/legal/terms'];
	const urls: { loc: string; lastmod?: string; img?: string }[] = [
		...fixed.map((p) => ({ loc: p })),
		...collections.items.map((c) => ({ loc: `/collections/${c.slug}` })),
		...products.items.map((p) => ({ loc: `/products/${p.slug}`, img: p.image?.url })),
		...posts.items.map((p) => ({ loc: `/journal/${p.slug}`, lastmod: p.published_at.slice(0, 10), img: p.cover?.url }))
	];
	const abs = (u: string) => (u.startsWith('http') ? u : SITE.url + u);
	const xml =
		'<?xml version="1.0" encoding="UTF-8"?>' +
		'<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:image="http://www.google.com/schemas/sitemap-image/1.1">' +
		urls
			.map(
				(u) =>
					`<url><loc>${abs(u.loc)}</loc>${u.lastmod ? `<lastmod>${u.lastmod}</lastmod>` : ''}${u.img ? `<image:image><image:loc>${abs(u.img)}</image:loc></image:image>` : ''}</url>`
			)
			.join('') +
		'</urlset>';
	return new Response(xml, { headers: { 'content-type': 'application/xml; charset=utf-8', 'cache-control': 'public, max-age=3600' } });
};
