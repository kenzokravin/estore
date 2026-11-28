import { api } from '$lib/server/api';
import { SITE } from '$lib/site';
import type { RequestHandler } from './$types';

const esc = (s: string) => s.replace(/[<>&'"]/g, (c) => ({ '<': '&lt;', '>': '&gt;', '&': '&amp;', "'": '&apos;', '"': '&quot;' })[c]!);

export const GET: RequestHandler = async (event) => {
	// Published only: archived posts leave the feed but keep their URL (PLAN 61).
	const posts = (await api(event).posts()).items;
	const items = posts
		.map(
			(p) => `<item><title>${esc(p.title)}</title><link>${SITE.url}/journal/${p.slug}</link><guid>${SITE.url}/journal/${p.slug}</guid><pubDate>${new Date(p.published_at).toUTCString()}</pubDate><description>${esc(p.excerpt)}</description></item>`
		)
		.join('');
	const xml = `<?xml version="1.0" encoding="UTF-8"?><rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom"><channel><title>Southstar Journal</title><link>${SITE.url}/journal</link><atom:link href="${SITE.url}/journal/rss.xml" rel="self" type="application/rss+xml"/><description>Field notes from the Southstar crew.</description><language>en-au</language>${items}</channel></rss>`;
	return new Response(xml, { headers: { 'content-type': 'application/rss+xml; charset=utf-8', 'cache-control': 'public, max-age=900' } });
};
