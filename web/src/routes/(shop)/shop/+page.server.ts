import { api } from '$lib/server/api';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const q = event.url.searchParams;
	const a = api(event);
	const [list, cols] = await Promise.all([
		a.products({
			q: q.get('q') ?? undefined,
			sort: q.get('sort') ?? undefined,
			collection: q.get('collection') ?? undefined,
			page: q.get('page') ?? undefined
		}),
		a.collections()
	]);
	return { list, collections: cols.items, q: q.get('q') ?? '', sort: q.get('sort') ?? '', collection: q.get('collection') ?? '' };
};
