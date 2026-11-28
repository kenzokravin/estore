import { error } from '@sveltejs/kit';
import { api } from '$lib/server/api';
import { PER_PAGE, pageParam } from '$lib/journal';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	const tag = event.params.tag;
	const page = pageParam(event.url);
	if (!page || !tag.trim() || tag.length > 60) error(404, 'Not found');
	const a = api(event);
	const [posts, archive] = await Promise.all([
		a.posts({ tag, include_archived: true, per_page: String(PER_PAGE), page: String(page) }),
		a.postsArchive()
	]);
	if (!posts.items.length) error(404, 'No posts with this tag');
	const pages = Math.max(1, Math.ceil(posts.total / PER_PAGE));
	const others = archive.tags.filter((t) => t.tag !== tag).slice(0, 12);
	return { tag, page, pages, posts, others };
};
