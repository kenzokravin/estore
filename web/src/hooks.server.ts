import type { Handle } from '@sveltejs/kit';
import { env } from '$env/dynamic/private';
import { currencyFromAcceptLanguage, isCurrency } from '$lib/currency';

const PRIVATE_PREFIXES = ['/admin', '/account', '/checkout', '/cart'];
const SESSION_COOKIES = ['ss_sid', 'ss_admin', 'ss_cart'];
const under = (path: string, prefixes: string[]) => prefixes.some((p) => path === p || path.startsWith(p + '/'));

/** Media origin for CSP img-src (runtime config, so it can't live in svelte.config.js). */
function mediaOrigin(): string | null {
	try {
		return env.MEDIA_BASE_URL ? new URL(env.MEDIA_BASE_URL).origin : null;
	} catch {
		return null;
	}
}

export const handle: Handle = async ({ event, resolve }) => {
	const path = event.url.pathname;
	const fromQuery = event.url.searchParams.get('currency')?.toUpperCase();
	const fromCookie = event.cookies.get('ss_cur');
	let currency = isCurrency(fromQuery) ? fromQuery : isCurrency(fromCookie) ? fromCookie : null;
	if (!currency) currency = currencyFromAcceptLanguage(event.request.headers.get('accept-language'));
	const setsCookie = fromCookie !== currency;
	if (setsCookie) {
		event.cookies.set('ss_cur', currency, { path: '/', maxAge: 60 * 60 * 24 * 365, httpOnly: false, sameSite: 'lax' });
	}
	event.locals.currency = currency;

	let res = await resolve(event);
	// Store paused (PLAN 66): the holding page is a temporary 503 so search engines keep the shop indexed.
	if (event.locals.paused && res.status === 200) {
		res = new Response(res.body, { status: 503, statusText: 'Service Unavailable', headers: res.headers });
		res.headers.set('Retry-After', '3600');
	}
	const h = res.headers;

	h.set('Permissions-Policy', 'camera=(), microphone=(), geolocation=(), payment=(self "https://js.stripe.com"), usb=(), interest-cohort=()');
	h.set('X-Content-Type-Options', 'nosniff');
	h.set('Referrer-Policy', 'strict-origin-when-cross-origin');

	const media = mediaOrigin();
	const csp = h.get('content-security-policy');
	if (csp && media) h.set('content-security-policy', csp.replace("img-src 'self'", `img-src 'self' ${media}`));

	if (under(path, ['/admin'])) {
		h.set('X-Robots-Tag', 'noindex, nofollow');
		h.set('X-Frame-Options', 'DENY');
	}

	// SECURITY.md DB-efficiency #6: let a shared cache absorb anonymous page views; never cache personal pages.
	const isHtml = (h.get('content-type') ?? '').startsWith('text/html');
	if (isHtml && !h.has('cache-control')) {
		const hasSession = SESSION_COOKIES.some((c) => event.cookies.get(c));
		if (under(path, PRIVATE_PREFIXES) || hasSession || setsCookie || h.has('set-cookie') || (event.request.method !== 'GET' && event.request.method !== 'HEAD') || res.status >= 400) {
			h.set('Cache-Control', 'private, no-store');
		} else {
			h.set('Cache-Control', 'public, s-maxage=60, stale-while-revalidate=300');
			// Prices depend on currency (cookie / Accept-Language).
			h.append('Vary', 'Cookie, Accept-Language');
		}
	} else if (under(path, PRIVATE_PREFIXES)) {
		h.set('Cache-Control', 'private, no-store');
	}
	return res;
};
