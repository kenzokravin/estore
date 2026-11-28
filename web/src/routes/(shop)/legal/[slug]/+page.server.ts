import { error } from '@sveltejs/kit';
import { api } from '$lib/server/api';
import type { PageServerLoad } from './$types';

const ALLOWED = new Set(['shipping', 'returns', 'privacy', 'terms']);

export const load: PageServerLoad = async (event) => {
	if (!ALLOWED.has(event.params.slug)) error(404, 'Page not found');
	const page = await api(event).page(event.params.slug);
	if (!page) error(404, 'Page not found');
	return { page };
};
