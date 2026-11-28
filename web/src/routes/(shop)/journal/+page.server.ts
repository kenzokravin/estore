import { redirect } from '@sveltejs/kit';
import { api } from '$lib/server/api';
import { tagPath } from '$lib/journal';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	// Old `?tag=` filter → the canonical tag page (which also lists archived posts).
	const tag = event.url.searchParams.get('tag')?.trim();
	if (tag) redirect(301, tagPath(tag));
	// Main list: published only — archived posts live in /journal/archive (PLAN 61).
	return { posts: await api(event).posts({ page: event.url.searchParams.get('page') ?? undefined }) };
};
