// Period presets (FINANCE 28), computed in Australia/Sydney. Dates are YYYY-MM-DD, inclusive.

export const PRESETS = [
	['today', 'Today'],
	['7d', '7D'],
	['30d', '30D'],
	['90d', '90D'],
	['mtd', 'MTD'],
	['qtd', 'QTD'],
	['fy', 'FY'],
	['ytd', 'YTD'],
	['12m', '12M'],
	['all', 'All Time'],
	['custom', 'Custom']
] as const;
export type Preset = (typeof PRESETS)[number][0];

export function sydneyToday(): string {
	// en-CA formats as YYYY-MM-DD.
	return new Intl.DateTimeFormat('en-CA', { timeZone: 'Australia/Sydney', year: 'numeric', month: '2-digit', day: '2-digit' }).format(new Date());
}

const iso = (d: Date) => d.toISOString().slice(0, 10);
const parse = (s: string) => new Date(`${s}T00:00:00Z`);
export const addDays = (s: string, n: number) => {
	const d = parse(s);
	d.setUTCDate(d.getUTCDate() + n);
	return iso(d);
};

/** [from, to] for a preset; `all` → from = null (api uses the earliest data). */
export function range(p: Preset, today = sydneyToday()): [string | null, string] {
	const t = parse(today);
	const y = t.getUTCFullYear();
	const m = t.getUTCMonth();
	switch (p) {
		case 'today':
			return [today, today];
		case '7d':
			return [addDays(today, -6), today];
		case '30d':
			return [addDays(today, -29), today];
		case '90d':
			return [addDays(today, -89), today];
		case 'mtd':
			return [iso(new Date(Date.UTC(y, m, 1))), today];
		case 'qtd':
			return [iso(new Date(Date.UTC(y, m - (m % 3), 1))), today];
		case 'fy': // AU financial year: 1 Jul – 30 Jun, to date
			return [iso(new Date(Date.UTC(m >= 6 ? y : y - 1, 6, 1))), today];
		case 'ytd':
			return [iso(new Date(Date.UTC(y, 0, 1))), today];
		case '12m':
			return [iso(new Date(Date.UTC(y - 1, m, t.getUTCDate() + 1))), today];
		default:
			return [null, today];
	}
}

export function fyLabel(today = sydneyToday()): string {
	const t = parse(today);
	const end = t.getUTCMonth() >= 6 ? t.getUTCFullYear() + 1 : t.getUTCFullYear();
	return `FY${String(end).slice(2)}`;
}
