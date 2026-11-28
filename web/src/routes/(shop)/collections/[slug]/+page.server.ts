import { error } from '@sveltejs/kit';
import { api } from '$lib/server/api';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const collection = await api(event).collection(event.params.slug);
	if (!collection) error(404, 'Collection not found');
	return { collection };
};
