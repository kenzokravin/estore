import { api } from '$lib/server/api';
import type { LayoutServerLoad } from './$types';

export const load: LayoutServerLoad = async (event) => {
	const a = api(event);
	const [settings, sale] = await Promise.all([a.settings(), a.activeSale()]);
	return { currency: event.locals.currency, settings, sale };
};
