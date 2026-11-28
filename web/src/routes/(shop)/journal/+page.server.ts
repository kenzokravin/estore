import { api } from '$lib/server/api';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const tag = event.url.searchParams.get('tag') ?? undefined;
	return { posts: await api(event).posts({ tag, page: event.url.searchParams.get('page') ?? undefined }), tag };
};
