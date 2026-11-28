import { env } from '$env/dynamic/public';

export const SITE = {
	name: 'Southstar',
	tagline: 'Built For The Salt',
	description: 'Technical coastal and marine apparel and gear, designed and tested on Australian water.',
	get url() {
		return (env.PUBLIC_SITE_URL || 'https://southstar.com.au').replace(/\/$/, '');
	},
	email: 'hello@southstar.com.au',
	locale: 'en_AU'
};

export const abs = (path: string) => (path.startsWith('http') ? path : `${SITE.url}${path.startsWith('/') ? '' : '/'}${path}`);
