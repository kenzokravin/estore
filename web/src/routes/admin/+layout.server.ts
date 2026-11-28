import { redirect } from '@sveltejs/kit';
import { dev } from '$app/environment';
import { adminGet } from '$lib/server/api';
import { canSee, type Role } from '$lib/admin/roles';
import type { LayoutServerLoad } from './$types';

export type AdminMe = { id: string; email: string; role: Role; totp_enabled: boolean; totp_required: boolean };

export const load: LayoutServerLoad = async (event) => {
	const { data, offline, status } = await adminGet<AdminMe>(event, '/api/admin/me');
	// Dev only: if the api isn't running, let the UI render against mock data.
	// ?as=finance|editor|fulfilment previews role-based nav in demo mode.
	const demo = dev && (offline || status >= 500);
	const as = event.url.searchParams.get('as') as Role | null;
	const me: AdminMe | null =
		data ?? (demo ? { id: 'demo', email: 'demo@southstar.local', role: as && ['owner', 'finance', 'editor', 'fulfilment'].includes(as) ? as : 'owner', totp_enabled: false, totp_required: false } : null);
	if (!me && event.url.pathname !== '/admin') redirect(303, '/admin');
	// SECURITY.md S5: owner/finance must enrol TOTP before anything else works.
	const totpPage = '/admin/security/totp';
	if (me?.totp_required && event.url.pathname !== totpPage) redirect(303, totpPage);
	if (me && event.url.pathname !== '/admin/security' && !event.url.pathname.startsWith('/admin/security/') && !canSee(me.role, event.url.pathname)) redirect(303, '/admin');
	return { me, demo };
};
