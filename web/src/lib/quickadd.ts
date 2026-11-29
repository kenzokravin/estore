import { call } from './client';
import { cart } from './cart.svelte';
import type { Product } from './types';

/**
 * Quick Add: one buyable variant → straight into the cart (resolves null). A size/colour choice
 * (or sold out) → resolves the full product so the caller can open the QuickAdd sheet. Throws on
 * API failure; callers fall back to the product page.
 */
export async function quickAdd(slug: string, currency?: string, reveal = true): Promise<Product | null> {
	const cur = currency ? `?currency=${encodeURIComponent(currency)}` : '';
	const full = await call<Product>('GET', `/api/products/${encodeURIComponent(slug)}${cur}`);
	const choice = full.options.some((o) => o.values.length > 1);
	const only = full.variants.length === 1 ? full.variants[0] : null;
	if (!choice && only?.in_stock) {
		await cart.add(only.id, 1, reveal);
		return null;
	}
	return full;
}
