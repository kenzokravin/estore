import { error } from '@sveltejs/kit';
import { api } from '$lib/server/api';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const a = api(event);
	const product = await a.product(event.params.slug);
	if (!product) error(404, 'Product not found');
	const col = product.collections.find((c) => c.slug !== 'all')?.slug;
	const related = col ? (await a.products({ collection: col })).items.filter((p) => p.slug !== product.slug).slice(0, 4) : [];
	return { product, related };
};
