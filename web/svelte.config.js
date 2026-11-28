import adapter from '@sveltejs/adapter-node';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

/** @type {import('@sveltejs/kit').Config} */
export default {
	preprocess: vitePreprocess(),
	kit: {
		adapter: adapter(),
		// csrf.checkOrigin is on by default (SECURITY.md S6) — don't disable it.
		// SECURITY.md S7. MEDIA_BASE_URL is runtime config, so hooks.server.ts appends it to img-src.
		csp: {
			mode: 'auto',
			directives: {
				'default-src': ['self'],
				'script-src': ['self', 'https://js.stripe.com'],
				// Svelte transitions inject <style> at runtime; inline styles stay allowed, scripts never.
				'style-src': ['self', 'unsafe-inline'],
				'img-src': ['self', 'data:', 'blob:', 'https://*.stripe.com'],
				'font-src': ['self', 'data:'], // fontsource subsets are inlined as data: URIs by Vite
				'connect-src': ['self', 'https://api.stripe.com', 'https://checkout.stripe.com'],
				'frame-src': ['https://js.stripe.com', 'https://hooks.stripe.com', 'https://checkout.stripe.com', 'https://www.youtube-nocookie.com'],
				'frame-ancestors': ['none'],
				'form-action': ['self'],
				'base-uri': ['self'],
				'object-src': ['none']
			}
		}
	}
};
