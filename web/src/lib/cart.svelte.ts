import { call, ApiFail } from './client';
import type { Cart } from './types';

class CartState {
	cart = $state<Cart | null>(null);
	open = $state(false);
	busy = $state(false);
	error = $state<string | null>(null);

	count = $derived(this.cart?.items.reduce((n, i) => n + i.qty, 0) ?? 0);

	private async run(fn: () => Promise<Cart>) {
		this.busy = true;
		this.error = null;
		try {
			this.cart = await fn();
		} catch (e) {
			this.error = e instanceof ApiFail ? e.message : 'Something went wrong.';
			throw e;
		} finally {
			this.busy = false;
		}
	}

	async load() {
		try {
			await this.run(() => call<Cart>('GET', '/api/cart'));
		} catch {
			/* offline: badge stays at 0 */
			this.error = null;
		}
	}
	/** `reveal`: open the drawer afterwards (off when already looking at the cart). */
	add(variant_id: string, qty = 1, reveal = true) {
		return this.run(() => call<Cart>('POST', '/api/cart/items', { variant_id, qty })).then(() => {
			if (reveal) this.open = true;
		});
	}
	setQty(id: string, qty: number) {
		return this.run(() =>
			qty <= 0 ? call<Cart>('DELETE', `/api/cart/items/${id}`) : call<Cart>('PATCH', `/api/cart/items/${id}`, { qty })
		);
	}
	/** Empty the cart (DELETE /api/cart/clear). */
	clear() {
		return this.run(() => call<Cart>('DELETE', '/api/cart/clear'));
	}
	applyCode(code: string) {
		return this.run(() => call<Cart>('POST', '/api/cart/code', { code }));
	}
	removeCode() {
		return this.run(() => call<Cart>('DELETE', '/api/cart/code'));
	}
}

export const cart = new CartState();
