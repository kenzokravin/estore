// Browser-side admin calls. All under /api/admin, cookie `ss_admin`.
import { goto } from '$app/navigation';
import { call, ApiFail } from '$lib/client';

/**
 * SECURITY.md S5: admin sessions idle out after 30 min. The api answers unauthenticated
 * /api/admin/* with 404 (to hide the surface), so on 401/404 we confirm via /me and, if the
 * session is gone, bounce to the login screen.
 */
let redirecting = false;
async function guard<T>(p: Promise<T>): Promise<T> {
	try {
		return await p;
	} catch (e) {
		if (e instanceof ApiFail && e.status === 403 && e.code === 'totp_enrollment_required' && !redirecting) {
			redirecting = true;
			await goto('/admin/security/totp');
			redirecting = false;
		} else if (e instanceof ApiFail && (e.status === 401 || e.status === 404) && !redirecting) {
			const alive = await call('GET', '/api/admin/me').then(
				() => true,
				(x) => !(x instanceof ApiFail && (x.status === 401 || x.status === 404))
			);
			if (!alive) {
				redirecting = true;
				await goto('/admin?expired=1', { invalidateAll: true });
				redirecting = false;
			}
		}
		throw e;
	}
}

export const adm = {
	get: <T>(path: string) => guard(call<T>('GET', `/api/admin${path}`)),
	post: <T>(path: string, body?: unknown) => guard(call<T>('POST', `/api/admin${path}`, body)),
	put: <T>(path: string, body: unknown) => guard(call<T>('PUT', `/api/admin${path}`, body)),
	del: <T>(path: string) => guard(call<T>('DELETE', `/api/admin${path}`))
};

export async function upload(file: File): Promise<import('$lib/types').Image> {
	const fd = new FormData();
	fd.append('file', file);
	const res = await fetch('/api/admin/uploads', { method: 'POST', body: fd, credentials: 'same-origin' });
	if (res.status === 401 || res.status === 404) await guard(Promise.reject(new ApiFail(res.status, 'unauthorized', 'Session expired')));
	if (!res.ok) throw new Error(`Upload failed (${res.status})`);
	return res.json();
}

export const qs = (o: Record<string, string | number | undefined | null>) => {
	const p = new URLSearchParams();
	for (const [k, v] of Object.entries(o)) if (v !== undefined && v !== null && v !== '') p.set(k, String(v));
	const s = p.toString();
	return s ? `?${s}` : '';
};
