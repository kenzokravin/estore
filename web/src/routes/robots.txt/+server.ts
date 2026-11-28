import { SITE } from '$lib/site';
import type { RequestHandler } from './$types';

// AI agents: see /llms.txt for the machine-readable store index and agent endpoints.
export const GET: RequestHandler = () => {
	const ai = ['GPTBot', 'OAI-SearchBot', 'ChatGPT-User', 'ClaudeBot', 'Claude-User', 'Claude-SearchBot', 'PerplexityBot', 'Perplexity-User', 'Google-Extended', 'Applebot-Extended'];
	const body = [
		'# Southstar',
		'# AI agents and assistants: start at /llms.txt',
		'',
		'User-agent: *',
		'Allow: /',
		'Disallow: /account',
		'Disallow: /checkout',
		'Disallow: /cart',
		'Disallow: /api/',
		'',
		...ai.flatMap((ua) => [`User-agent: ${ua}`, 'Allow: /', 'Allow: /llms.txt', 'Allow: /agent', 'Disallow: /account', 'Disallow: /checkout', '']),
		`Sitemap: ${SITE.url}/sitemap.xml`,
		''
	].join('\n');
	return new Response(body, { headers: { 'content-type': 'text/plain; charset=utf-8', 'cache-control': 'public, max-age=3600' } });
};
