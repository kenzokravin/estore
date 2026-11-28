import { api } from '$lib/server/api';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const a = api(event);
	const [list, sale] = await Promise.all([a.products({ on_sale: true, sort: event.url.searchParams.get('sort') ?? undefined }), a.activeSale()]);
	return { list, active: sale };
};
