import { env } from '$env/dynamic/private';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async ({ url, fetch, request }) => {
	const sid = url.searchParams.get('session_id');
	if (!sid) return { status: 'unknown', order_number: null };
	try {
		const res = await fetch(`${env.API_URL ?? 'http://localhost:8080'}/api/checkout/status?session_id=${encodeURIComponent(sid)}`, {
			headers: { cookie: request.headers.get('cookie') ?? '' }
		});
		if (!res.ok) return { status: 'unknown', order_number: null };
		return (await res.json()) as { status: string; order_number: string | null };
	} catch {
		return { status: 'unknown', order_number: null };
	}
};
