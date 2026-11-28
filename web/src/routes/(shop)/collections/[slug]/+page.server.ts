import { error } from '@sveltejs/kit';
import { api } from '$lib/server/api';
import { parseFilters, toApiQuery } from '$lib/filters';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const a = api(event);
	const filters = parseFilters(event.url);
	const [collection, list] = await Promise.all([
		a.collection(event.params.slug),
		a.products({ ...toApiQuery(filters, event.locals.currency, event.params.slug), per_page: '24' })
	]);
	if (!collection) error(404, 'Collection not found');
	return { collection, list, filters, currency: event.locals.currency };
};
