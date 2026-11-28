// Mobile menu sections. Product-type links point at collections (see seed: outerwear, shirts, equipment).
export type NavSection = { title: string; links: { href: string; label: string }[] };

export const MENU: NavSection[] = [
	{
		title: 'Outerwear',
		links: [{ href: '/collections/outerwear', label: 'All Outerwear' }]
	},
	{
		title: 'Shirts',
		links: [
			{ href: '/collections/shirts', label: 'All Shirts' },
			{ href: '/collections/fishing', label: 'Fishing' },
			{ href: '/collections/sailing', label: 'Sailing' }
		]
	},
	{
		title: 'Equipment',
		links: [
			{ href: '/collections/equipment', label: 'All Equipment' },
			{ href: '/collections/gear', label: 'Gear' }
		]
	},
	{
		title: 'Discover',
		links: [
			{ href: '/journal', label: 'Journal' },
			{ href: '/journal/archive', label: 'Archive' },
			{ href: '/about', label: 'About' },
			{ href: '/operators', label: 'Commercial Accounts' },
			{ href: '/affiliates', label: 'Affiliates' }
		]
	}
];
