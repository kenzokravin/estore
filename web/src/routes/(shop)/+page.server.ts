import { api } from '$lib/server/api';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const a = api(event);
	const [featured, posts] = await Promise.all([a.products({ featured: true }), a.posts()]);
	return { featured: featured.items.slice(0, 4), posts: posts.items.slice(0, 3) };
};
