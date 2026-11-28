export type Role = 'owner' | 'finance' | 'editor' | 'fulfilment';

/** Section → roles that can see it. Write access is narrower; see canWrite. */
export const NAV: { group: string; items: { href: string; label: string; roles: Role[] }[] }[] = [
	{ group: '', items: [{ href: '/admin', label: 'Dashboard', roles: ['owner', 'finance', 'editor', 'fulfilment'] }] },
	{
		group: 'Sell',
		items: [
			{ href: '/admin/orders', label: 'Orders', roles: ['owner', 'fulfilment'] },
			{ href: '/admin/returns', label: 'Returns', roles: ['owner', 'fulfilment'] },
			{ href: '/admin/sales', label: 'Sales', roles: ['owner', 'editor'] },
			{ href: '/admin/discounts', label: 'Discount Codes', roles: ['owner', 'editor'] },
			{ href: '/admin/customers', label: 'Customers', roles: ['owner', 'finance'] }
		]
	},
	{
		group: 'Catalogue',
		items: [
			{ href: '/admin/products', label: 'Products', roles: ['owner', 'editor'] },
			{ href: '/admin/collections', label: 'Collections', roles: ['owner', 'editor'] },
			{ href: '/admin/size-charts', label: 'Size Charts', roles: ['owner', 'editor'] },
			{ href: '/admin/inventory', label: 'Inventory', roles: ['owner', 'finance', 'fulfilment'] }
		]
	},
	{
		group: 'Content',
		items: [
			{ href: '/admin/journal', label: 'Journal', roles: ['owner', 'editor'] },
			{ href: '/admin/pages', label: 'Pages', roles: ['owner', 'editor'] },
			{ href: '/admin/newsletter', label: 'Newsletter', roles: ['owner', 'editor'] },
			{ href: '/admin/subscribers', label: 'Subscribers', roles: ['owner', 'editor'] }
		]
	},
	{
		group: 'Partners',
		items: [
			{ href: '/admin/affiliates', label: 'Affiliates', roles: ['owner'] },
			{ href: '/admin/operators', label: 'Operators', roles: ['owner'] }
		]
	},
	{ group: 'Money', items: [{ href: '/admin/finance', label: 'Finance', roles: ['owner', 'finance'] }] },
	{
		group: 'System',
		items: [
			{ href: '/admin/settings', label: 'Settings', roles: ['owner'] },
			{ href: '/admin/audit', label: 'Audit Log', roles: ['owner'] },
			{ href: '/admin/logins', label: 'Login History', roles: ['owner'] },
			{ href: '/admin/webhooks', label: 'Webhooks', roles: ['owner'] }
		]
	}
];

export function canSee(role: Role | undefined, path: string): boolean {
	if (!role) return false;
	if (role === 'owner') return true;
	const all = NAV.flatMap((g) => g.items);
	const hit = all.filter((i) => i.href !== '/admin' && (path === i.href || path.startsWith(i.href + '/'))).sort((a, b) => b.href.length - a.href.length)[0];
	return hit ? hit.roles.includes(role) : path === '/admin';
}

/** Finance has read-only access to inventory + customers. */
export function canWrite(role: Role | undefined, section: 'inventory' | 'customers' | 'finance' | 'sales'): boolean {
	if (!role) return false;
	if (role === 'owner') return true;
	if (section === 'inventory') return role === 'fulfilment';
	if (section === 'finance') return role === 'finance';
	if (section === 'sales') return role === 'editor';
	return false;
}
