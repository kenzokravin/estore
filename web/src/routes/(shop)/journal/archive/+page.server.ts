import { api } from '$lib/server/api';
import { sydneyYM } from '$lib/journal';
import type { PostSummary } from '$lib/types';
import type { PageServerLoad } from './$types';

/** Titles shown per month before "View All" (the month page has the rest). */
const PER_MONTH = 6;

export const load: PageServerLoad = async (event) => {
	const a = api(event);
	// Archive counts + the latest 100 posts (incl. archived) for the compact per-month lists: 2 requests.
	const [archive, recent] = await Promise.all([a.postsArchive(), a.posts({ include_archived: true, per_page: '100' })]);
	const byMonth: Record<string, PostSummary[]> = {};
	for (const p of recent.items) {
		const { year, month } = sydneyYM(p.published_at);
		const k = `${year}-${month}`;
		const list = (byMonth[k] ??= []);
		if (list.length < PER_MONTH) list.push(p);
	}
	const total = archive.years.reduce((n, y) => n + y.count, 0);
	return { archive, byMonth, total };
};
