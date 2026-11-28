// Journal archive helpers (PLAN 61). Months are Australia/Sydney wall time, matching the api.
import type { JournalArchive } from './types';

export const TZ = 'Australia/Sydney';
export const PER_PAGE = 24;

export const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

const ymFmt = new Intl.DateTimeFormat('en-AU', { timeZone: TZ, year: 'numeric', month: 'numeric' });

/** Sydney calendar year + month (1–12) of an ISO timestamp. */
export function sydneyYM(iso: string): { year: number; month: number } {
	const parts = ymFmt.formatToParts(new Date(iso));
	return { year: Number(parts.find((p) => p.type === 'year')!.value), month: Number(parts.find((p) => p.type === 'month')!.value) };
}

export const pad2 = (n: number) => String(n).padStart(2, '0');
export const monthPath = (year: number, month: number) => `/journal/${year}/${pad2(month)}`;
export const tagPath = (tag: string) => `/journal/tag/${encodeURIComponent(tag)}`;
export const monthLabel = (year: number, month: number) => `${MONTHS[month - 1]} ${year}`;

/** Short Sydney date, e.g. "08 Nov". */
export const shortDate = (iso: string) => new Date(iso).toLocaleDateString('en-AU', { timeZone: TZ, day: '2-digit', month: 'short' });

/** Months with posts, newest first (flattened archive). */
export function monthList(a: JournalArchive): { year: number; month: number; count: number }[] {
	return a.years.flatMap((y) => y.months.map((m) => ({ year: y.year, month: m.month, count: m.count })));
}

/** Neighbouring months that have posts: `newer` / `older` (null at the ends). */
export function neighbours(a: JournalArchive, year: number, month: number) {
	const list = monthList(a);
	const i = list.findIndex((m) => m.year === year && m.month === month);
	return { newer: i > 0 ? list[i - 1] : null, older: i >= 0 && i < list.length - 1 ? list[i + 1] : null };
}

/** `?page=` → 1-based page number; null if malformed. */
export function pageParam(url: URL): number | null {
	const raw = url.searchParams.get('page');
	if (raw === null) return 1;
	return /^[1-9]\d{0,3}$/.test(raw) ? Number(raw) : null;
}

export type Crumb = { name: string; href: string };

/** schema.org BreadcrumbList for `Seo` jsonld (absolute URLs via `abs`). */
export function crumbsLd(items: Crumb[], abs: (p: string) => string) {
	return {
		'@context': 'https://schema.org',
		'@type': 'BreadcrumbList',
		itemListElement: items.map((c, i) => ({ '@type': 'ListItem', position: i + 1, name: c.name, item: abs(c.href) }))
	};
}

/** schema.org CollectionPage (part of the journal Blog) listing the given post slugs. */
export function collectionLd(o: { name: string; description: string; path: string; slugs: string[] }, abs: (p: string) => string, site: string) {
	return {
		'@context': 'https://schema.org',
		'@type': 'CollectionPage',
		name: o.name,
		description: o.description,
		url: abs(o.path),
		isPartOf: { '@type': 'Blog', name: `${site} Journal`, url: abs('/journal') },
		mainEntity: {
			'@type': 'ItemList',
			numberOfItems: o.slugs.length,
			itemListElement: o.slugs.map((s, i) => ({ '@type': 'ListItem', position: i + 1, url: abs(`/journal/${s}`) }))
		}
	};
}
