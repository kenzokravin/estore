import type { ParamMatcher } from '@sveltejs/kit';

/** Two-digit month 01–12 (canonical form; `/journal/2026/1` doesn't match → 404). */
export const match: ParamMatcher = (p) => /^(0[1-9]|1[0-2])$/.test(p);
