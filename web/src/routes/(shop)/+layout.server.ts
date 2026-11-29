import { api, adminGet } from '$lib/server/api';
import type { LayoutServerLoad } from './$types';

/** Reachable while paused: legal pages (privacy is linked from the signup form). */
const OPEN_WHILE_PAUSED = ['/legal'];

export const load: LayoutServerLoad = async (event) => {
	const a = api(event);
	const [settings, sale] = await Promise.all([a.settings(), a.activeSale()]);
	let paused = false;
	let pausePreview = false;
	const path = event.url.pathname;
	if (settings.pause?.enabled && !OPEN_WHILE_PAUSED.some((p) => path === p || path.startsWith(p + '/'))) {
		// A signed-in admin sees the real site (with a banner) to check it before reopening.
		const admin = event.cookies.get('ss_admin') ? await adminGet(event, '/api/admin/me') : null;
		pausePreview = admin?.status === 200;
		paused = !pausePreview;
		event.locals.paused = paused;
	}
	return { currency: event.locals.currency, settings, sale, paused, pausePreview };
};
