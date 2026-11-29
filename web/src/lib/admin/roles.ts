// PLAN 19a: exactly two admin roles. Superadmin sees everything; admin runs the store day to day.
import type { IconName } from './icons';

export type Role = 'superadmin' | 'admin';
export const ROLES: Role[] = ['superadmin', 'admin'];
export const ROLE_LABEL: Record<Role, string> = { superadmin: 'Superadmin', admin: 'Admin' };

export type NavItem = { href: string; label: string; icon: IconName; superOnly?: boolean; badge?: 'todo' };
export type NavGroup = { id: string; label: string; icon: IconName; items: NavItem[] };

export const NAV: NavGroup[] = [
	{
		id: 'overview',
		label: 'Overview',
		icon: 'grid',
		items: [
			{ href: '/admin', label: 'Dashboard', icon: 'home', badge: 'todo' },
			{ href: '/admin/data', label: 'Data', icon: 'chart', superOnly: true }
		]
	},
	{
		id: 'catalogue',
		label: 'Catalogue',
		icon: 'tag',
		items: [
			{ href: '/admin/products', label: 'Products', icon: 'shirt' },
			{ href: '/admin/collections', label: 'Collections', icon: 'stack' },
			{ href: '/admin/shop-categories', label: 'Shop Categories', icon: 'grid' },
			{ href: '/admin/size-charts', label: 'Size Charts', icon: 'ruler' },
			{ href: '/admin/inventory', label: 'Inventory', icon: 'box' }
		]
	},
	{
		id: 'marketing',
		label: 'Sales & Marketing',
		icon: 'megaphone',
		items: [
			{ href: '/admin/sales', label: 'Sales', icon: 'percent' },
			{ href: '/admin/discounts', label: 'Discounts', icon: 'ticket' },
			{ href: '/admin/banners', label: 'Banners', icon: 'megaphone' },
			{ href: '/admin/newsletter', label: 'Newsletter', icon: 'mail' },
			{ href: '/admin/subscribers', label: 'Subscribers', icon: 'users' },
			{ href: '/admin/journal', label: 'Journal', icon: 'pen' },
			{ href: '/admin/pages', label: 'Pages', icon: 'doc' }
		]
	},
	{
		id: 'orders',
		label: 'Orders',
		icon: 'cart',
		items: [
			{ href: '/admin/orders', label: 'Orders', icon: 'cart' },
			{ href: '/admin/returns', label: 'Returns', icon: 'return' },
			{ href: '/admin/customers', label: 'Customers', icon: 'user' }
		]
	},
	{
		id: 'partners',
		label: 'Partners',
		icon: 'handshake',
		items: [
			{ href: '/admin/affiliates', label: 'Affiliates', icon: 'link' },
			{ href: '/admin/operators', label: 'Operators', icon: 'anchor' }
		]
	},
	{
		id: 'finance',
		label: 'Finance',
		icon: 'coins',
		items: [{ href: '/admin/finance', label: 'Finance', icon: 'coins', superOnly: true }]
	},
	{
		// PLAN 38: agentic commerce — the store's main mission. Superadmin only.
		id: 'agents',
		label: 'Agents',
		icon: 'agent',
		items: [
			{ href: '/admin/agents', label: 'Agent Dashboard', icon: 'chart', superOnly: true },
			{ href: '/admin/agents/platforms', label: 'Platforms', icon: 'plug', superOnly: true },
			{ href: '/admin/agents/feed', label: 'Feed Quality', icon: 'feed', superOnly: true }
		]
	},
	{
		id: 'system',
		label: 'System',
		icon: 'gear',
		items: [
			{ href: '/admin/users', label: 'Users', icon: 'key', superOnly: true },
			{ href: '/admin/audit', label: 'Audit Log', icon: 'list', superOnly: true },
			{ href: '/admin/webhooks', label: 'Webhooks', icon: 'bolt', superOnly: true },
			{ href: '/admin/logins', label: 'Logins', icon: 'login', superOnly: true },
			{ href: '/admin/sessions', label: 'Sessions', icon: 'monitor', superOnly: true },
			{ href: '/admin/settings', label: 'Settings', icon: 'gear', superOnly: true },
			{ href: '/admin/security', label: 'Security', icon: 'shield' }
		]
	}
];

export const isSuper = (role: Role | undefined) => role === 'superadmin';

/** Nav filtered for a role (groups with nothing left are dropped). */
export function navFor(role: Role | undefined): NavGroup[] {
	if (!role) return [];
	return NAV.map((g) => ({ ...g, items: g.items.filter((i) => !i.superOnly || isSuper(role)) })).filter((g) => g.items.length);
}

/** Longest nav href that owns `path` ('/admin' only matches itself). */
export function owner(path: string): NavItem | undefined {
	return NAV.flatMap((g) => g.items)
		.filter((i) => (i.href === '/admin' ? path === '/admin' : path === i.href || path.startsWith(i.href + '/')))
		.sort((a, b) => b.href.length - a.href.length)[0];
}

export function canSee(role: Role | undefined, path: string): boolean {
	if (!role) return false;
	if (isSuper(role)) return true;
	const hit = owner(path);
	return hit ? !hit.superOnly : true;
}

/** Write access per section. Finance is superadmin-only; admins write everything else they can see. */
export function canWrite(role: Role | undefined, section: 'inventory' | 'customers' | 'finance' | 'sales'): boolean {
	if (!role) return false;
	return isSuper(role) || section !== 'finance';
}
