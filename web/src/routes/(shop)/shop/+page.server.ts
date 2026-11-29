import { api } from '$lib/server/api';
import { parseFilters, toApiQuery } from '$lib/filters';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const filters = parseFilters(event.url);
	const a = api(event);
	const [list, categories] = await Promise.all([
		a.products({ ...toApiQuery(filters, event.locals.currency), per_page: '24' }),
		a.shopCategories()
	]);
	return { list, categories, filters, currency: event.locals.currency };
};
