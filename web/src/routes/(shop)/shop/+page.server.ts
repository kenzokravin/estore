import { api } from '$lib/server/api';
import { parseFilters, toApiQuery } from '$lib/filters';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const filters = parseFilters(event.url);
	const list = await api(event).products({ ...toApiQuery(filters, event.locals.currency), per_page: '24' });
	return { list, filters, currency: event.locals.currency };
};
