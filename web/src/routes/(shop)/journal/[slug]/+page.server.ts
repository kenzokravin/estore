import { error } from '@sveltejs/kit';
import { api } from '$lib/server/api';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const a = api(event);
	const post = await a.post(event.params.slug);
	if (!post) error(404, 'Post not found');
	const more = (await a.posts()).items.filter((p) => p.slug !== post.slug).slice(0, 2);
	return { post, more };
};
