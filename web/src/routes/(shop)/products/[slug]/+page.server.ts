import { error } from '@sveltejs/kit';
import { api } from '$lib/server/api';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const a = api(event);
	const [product, related] = await Promise.all([a.product(event.params.slug), a.recommendations(event.params.slug)]);
	if (!product) error(404, 'Product not found');
	return { product, related };
};
