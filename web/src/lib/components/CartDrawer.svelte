<script lang="ts">
	import { fade, fly } from 'svelte/transition';
	import { cart } from '$lib/cart.svelte';
	import Icon from './Icon.svelte';
	import CartSuggestions from './CartSuggestions.svelte';

	let panel = $state<HTMLElement | null>(null);
	$effect(() => {
		if (cart.open) panel?.focus();
	});
	const close = () => (cart.open = false);

	// Clear All is two-step: first tap arms it ("Confirm Clear"), a second within 3 s empties the cart.
	let armed = $state(false);
	let disarm: ReturnType<typeof setTimeout> | undefined;
	async function clearAll() {
		if (!armed) {
			armed = true;
			clearTimeout(disarm);
			disarm = setTimeout(() => (armed = false), 3000);
			return;
		}
		clearTimeout(disarm);
		armed = false;
		await cart.clear().catch(() => {});
	}
</script>

<!-- Escape inside the Quick Add sheet closes the sheet only, not the drawer behind it. -->
<svelte:window onkeydown={(e) => cart.open && e.key === 'Escape' && !document.querySelector('dialog[open]') && close()} />

{#if cart.open}
	<div class="scrim" transition:fade={{ duration: 200 }} onclick={close} role="presentation"></div>
	<aside class="drawer" aria-label="Cart" tabindex="-1" bind:this={panel} transition:fly={{ x: 40, duration: 250 }}>
		<header>
			<h2 class="h">Cart <span class="mono count">({cart.count})</span></h2>
			<div class="hd-r">
				{#if cart.count}
					<button class="clear" class:armed disabled={cart.busy} onclick={clearAll} aria-live="polite">{armed ? 'Confirm Clear' : 'Clear All'}</button>
				{/if}
				<button class="x" aria-label="Close cart" onclick={close}><Icon name="close" /></button>
			</div>
		</header>

		{#if !cart.cart || cart.cart.items.length === 0}
			<div class="body">
				<div class="empty">
					<p>Your cart is empty.</p>
					<a class="btn" href="/shop" onclick={close}>Shop Now</a>
				</div>
				<div class="sg"><CartSuggestions /></div>
			</div>
		{:else}
			<div class="body">
			<ul class="items">
				{#each cart.cart.items as it (it.id)}
					<li>
						<a href="/products/{it.product_slug}" class="thumb" onclick={close}>
							{#if it.image}<img src={it.image.url} alt={it.image.alt} width="96" height="120" loading="lazy" />{/if}
						</a>
						<div class="info">
							<a href="/products/{it.product_slug}" onclick={close}><strong>{it.title}</strong></a>
							<p class="label">{Object.values(it.options).join(' / ')}</p>
							<div class="qty">
								<button aria-label="Decrease" disabled={cart.busy} onclick={() => cart.setQty(it.id, it.qty - 1)}><Icon name="minus" size={14} /></button>
								<span class="mono">{it.qty}</span>
								<button aria-label="Increase" disabled={cart.busy} onclick={() => cart.setQty(it.id, it.qty + 1)}><Icon name="plus" size={14} /></button>
							</div>
						</div>
						<span class="mono line">{it.line.formatted}</span>
					</li>
				{/each}
			</ul>
			</div>
			<footer>
				<div class="sg"><CartSuggestions compact /></div>
				<div class="row"><span class="label">Subtotal</span><span class="mono">{cart.cart.subtotal.formatted}</span></div>
				{#if cart.cart.discount}
					<div class="row"><span class="label">Discount ({cart.cart.code})</span><span class="mono">−{cart.cart.discount.formatted}</span></div>
				{/if}
				<p class="note">{cart.cart.shipping_note}</p>
				<a class="btn block" href="/checkout" onclick={close}>Checkout · {cart.cart.total.formatted}</a>
				<a class="view" href="/cart" onclick={close}>View Cart</a>
			</footer>
		{/if}
		{#if cart.error}<p class="notice err" role="alert">{cart.error}</p>{/if}
	</aside>
{/if}

<style>
	.scrim {
		position: fixed;
		inset: 0;
		background: rgb(10 10 10 / 0.35);
		z-index: 80;
	}
	.drawer {
		position: fixed;
		z-index: 81;
		top: 0;
		right: 0;
		bottom: 0;
		width: min(440px, 100vw);
		background: var(--white);
		display: flex;
		flex-direction: column;
		outline: none;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: center;
		padding: 16px 20px;
		border-bottom: var(--rule);
	}
	h2 {
		font-size: 20px;
	}
	.count {
		font-size: 12px;
		color: var(--grey-2);
	}
	.x,
	.qty button {
		border: 0;
		background: none;
		cursor: pointer;
		display: grid;
		place-items: center;
	}
	.x {
		width: 40px;
		height: 40px;
	}
	.empty {
		padding: 40px 20px;
		display: grid;
		gap: 20px;
		justify-items: start;
	}
	/* Items + suggestions scroll together; the checkout footer stays pinned. */
	.body {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	.items {
		list-style: none;
		margin: 0;
		padding: 0 20px;
	}
	.sg {
		padding: 20px 0 24px 20px; /* row bleeds off the right edge so the next card peeks */
	}
	/* In the footer: sits just above the subtotal, bleeding to the drawer's right edge. */
	footer .sg {
		margin: -4px -20px 4px 0;
		padding: 0 0 14px;
		border-bottom: var(--rule);
	}
	footer .sg:not(:has(.sugg)) {
		display: none;
	}
	.hd-r {
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.clear {
		border: 0;
		background: none;
		padding: 6px 4px;
		cursor: pointer;
		font-family: var(--font-body);
		font-size: 11px;
		font-weight: 600;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--grey-2);
		text-decoration: underline;
		text-underline-offset: 3px;
		transition: color var(--dur-fast) var(--ease);
	}
	.clear:hover {
		color: var(--ink);
	}
	.clear.armed {
		color: var(--accent);
	}
	.items li {
		display: grid;
		grid-template-columns: 80px 1fr auto;
		gap: 14px;
		padding: 18px 0;
		border-bottom: var(--rule);
	}
	.thumb {
		aspect-ratio: 4 / 5;
		background: var(--grey-1);
		overflow: hidden;
	}
	.thumb img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.info strong {
		font-size: 14px;
		font-weight: 500;
	}
	.info .label {
		margin: 4px 0 10px;
	}
	.qty {
		display: inline-flex;
		align-items: center;
		border: var(--rule);
	}
	.qty button {
		width: 32px;
		height: 32px;
	}
	.qty span {
		min-width: 24px;
		text-align: center;
		font-size: 13px;
	}
	.line {
		font-size: 13px;
	}
	footer {
		padding: 20px;
		border-top: var(--rule);
		display: grid;
		gap: 10px;
	}
	.row {
		display: flex;
		justify-content: space-between;
	}
	.note {
		font-size: 12px;
		color: var(--grey-2);
		margin: 0;
	}
	.view {
		text-align: center;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		text-decoration: underline;
		text-underline-offset: 3px;
		padding: 6px;
	}
</style>
