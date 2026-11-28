import type { ParamMatcher } from '@sveltejs/kit';

/** `/journal/[year=year]/…`: four digits, 2000–2100 (the api's range). Keeps month pages off `/journal/[slug]`. */
export const match: ParamMatcher = (p) => /^\d{4}$/.test(p) && Number(p) >= 2000 && Number(p) <= 2100;
