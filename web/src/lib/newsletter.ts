// Popup bookkeeping. localStorage may throw (private mode) — always guard.
const KEY_DISMISS = 'ss_nl_dismissed_at';
const KEY_SUB = 'ss_nl_subscribed';
const FOURTEEN_DAYS = 14 * 24 * 60 * 60 * 1000;

function get(k: string): string | null {
	try {
		return localStorage.getItem(k);
	} catch {
		return null;
	}
}
function set(k: string, v: string) {
	try {
		localStorage.setItem(k, v);
	} catch {
		/* ignore */
	}
}

export const markSubscribed = () => set(KEY_SUB, '1');
export const markDismissed = () => set(KEY_DISMISS, String(Date.now()));

export function shouldShowPopup(): boolean {
	if (get(KEY_SUB)) return false;
	const at = Number(get(KEY_DISMISS) ?? 0);
	return !at || Date.now() - at > FOURTEEN_DAYS;
}

export const POPUP_EXCLUDED = ['/checkout', '/admin', '/agent', '/account', '/community'];
export const isExcluded = (path: string) => POPUP_EXCLUDED.some((p) => path === p || path.startsWith(p + '/'));
