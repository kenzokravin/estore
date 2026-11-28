// First visit per browser session → POST /api/visit. Never on /admin.
export function trackVisit(url: URL) {
	if (url.pathname === '/admin' || url.pathname.startsWith('/admin/')) return;
	try {
		if (sessionStorage.getItem('ss_visit')) return;
		sessionStorage.setItem('ss_visit', '1');
	} catch {
		/* storage blocked — still send once per page load */
	}
	const p = url.searchParams;
	const body = {
		landing: url.pathname + url.search,
		referrer: document.referrer || null,
		utm_source: p.get('utm_source'),
		utm_medium: p.get('utm_medium'),
		utm_campaign: p.get('utm_campaign'),
		utm_content: p.get('utm_content'),
		utm_term: p.get('utm_term'),
		ref: p.get('ref')
	};
	fetch('/api/visit', {
		method: 'POST',
		credentials: 'same-origin',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify(body),
		keepalive: true
	}).catch(() => {});
}
