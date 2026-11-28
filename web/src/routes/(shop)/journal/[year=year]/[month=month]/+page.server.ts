import { error } from '@sveltejs/kit';
import { api } from '$lib/server/api';
import { PER_PAGE, neighbours, pageParam } from '$lib/journal';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const year = Number(event.params.year);
	const month = Number(event.params.month);
	const page = pageParam(event.url);
	if (!page) error(404, 'Not found');
	const a = api(event);
	const [posts, archive] = await Promise.all([
		a.posts({ year: String(year), month: String(month), include_archived: true, per_page: String(PER_PAGE), page: String(page) }),
		a.postsArchive()
	]);
	// Empty month or a page past the end → 404 (no thin pages in the index).
	if (!posts.items.length) error(404, 'No posts this month');
	const pages = Math.max(1, Math.ceil(posts.total / PER_PAGE));
	return { year, month, page, pages, posts, ...neighbours(archive, year, month) };
};
