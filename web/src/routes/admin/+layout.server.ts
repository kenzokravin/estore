import { redirect } from '@sveltejs/kit';
import { dev } from '$app/environment';
import { adminGet } from '$lib/server/api';
import { canSee, ROLES, type Role } from '$lib/admin/roles';
import type { LayoutServerLoad } from './$types';

export type AdminMe = { id: string; email: string; role: Role; totp_enabled: boolean; totp_required: boolean };

export const load: LayoutServerLoad = async (event) => {
	const path = event.url.pathname;
	// Invite links are opened signed out (token-gated; the page talks to the api itself).
	if (path.startsWith('/admin/invite/')) return { me: null, demo: false };
	const { data, offline, status } = await adminGet<AdminMe>(event, '/api/admin/me');
	// Dev only: if the api isn't running, let the UI render against mock data.
	// ?as=admin previews the admin role's nav in demo mode.
	const demo = dev && (offline || status >= 500);
	const as = event.url.searchParams.get('as') as Role | null;
	const me: AdminMe | null =
		data ?? (demo ? { id: 'demo', email: 'demo@southstar.local', role: as && ROLES.includes(as) ? as : 'superadmin', totp_enabled: false, totp_required: false } : null);
	if (!me && path !== '/admin') redirect(303, '/admin');
	// SECURITY.md S5 / PLAN 19a: 2FA is mandatory for both roles — enrol before anything else works.
	const totpPage = '/admin/security/totp';
	if (me?.totp_required && path !== totpPage) redirect(303, totpPage);
	if (me && path !== '/admin/security' && !path.startsWith('/admin/security/') && !canSee(me.role, path)) redirect(303, '/admin');
	return { me, demo };
};
