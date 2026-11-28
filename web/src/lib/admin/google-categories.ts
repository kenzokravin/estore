// Common Google product taxonomy ids for Southstar's range (full list: Google Merchant Center
// "product taxonomy"). Any other id can be typed in.
export const GOOGLE_CATEGORIES: { id: number; path: string }[] = [
	{ id: 166, path: 'Apparel & Accessories' },
	{ id: 1604, path: 'Apparel & Accessories > Clothing' },
	{ id: 212, path: 'Clothing > Shirts & Tops' },
	{ id: 5322, path: 'Clothing > Activewear' },
	{ id: 203, path: 'Clothing > Outerwear' },
	{ id: 5598, path: 'Clothing > Outerwear > Coats & Jackets' },
	{ id: 207, path: 'Clothing > Shorts' },
	{ id: 211, path: 'Clothing > Swimwear' },
	{ id: 173, path: 'Clothing Accessories > Hats' },
	{ id: 178, path: 'Clothing Accessories > Sunglasses' },
	{ id: 187, path: 'Apparel & Accessories > Shoes' },
	{ id: 5181, path: 'Luggage & Bags' },
	{ id: 100, path: 'Luggage & Bags > Backpacks' },
	{ id: 988, path: 'Sporting Goods' },
	{ id: 1011, path: 'Sporting Goods > Outdoor Recreation' },
	{ id: 3334, path: 'Outdoor Recreation > Fishing' }
];

export const categoryLabel = (id: number | null | undefined) =>
	id == null ? '—' : (GOOGLE_CATEGORIES.find((c) => c.id === id)?.path ?? `#${id}`);
