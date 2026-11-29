<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import type { Product, ProductSummary } from '$lib/types';
	import { call } from '$lib/client';
	import { cart } from '$lib/cart.svelte';
	import { quickAdd } from '$lib/quickadd';
	import Price from './Price.svelte';
	import Icon from './Icon.svelte';
	import QuickAdd from './QuickAdd.svelte';

	// Cart "You Might Also Like" (PLAN 67): bought-together / popular items, never what's already in the
	// cart. Short swipe row of compact cards with a circle quick-add. Hidden when there's nothing to show.
	let {
		reveal = true,
		max = 8,
		compact = false
	}: { /** open the drawer after adding */ reveal?: boolean; max?: number; /** smaller cards (cart drawer footer) */ compact?: boolean } = $props();

	let items = $state<ProductSummary[]>([]);
	let busy = $state<string | null>(null);
	let sheet = $state<Product | null>(null);

	const inCart = $derived(new Set(cart.cart?.items.map((i) => i.product_slug) ?? []));
	// Refetch only when the set of products in the cart changes (not on qty changes).
	const key = $derived([...inCart].sort().join(','));
	const shown = $derived(items.filter((p) => !inCart.has(p.slug)).slice(0, max));

	// Priced in the cart's own currency so suggestions match the lines above them.
	const currency = $derived(cart.cart?.subtotal.currency ?? page.data.currency);
	$effect(() => {
		void key;
		const cur = currency ? `?currency=${encodeURIComponent(currency)}` : '';
		let stale = false;
		call<ProductSummary[]>('GET', `/api/cart/suggestions${cur}`)
			.then((r) => !stale && (items = r))
			.catch(() => {
				/* optional section: stay hidden */
			});
		return () => (stale = true);
	});

	async function quick(p: ProductSummary) {
		busy = p.id;
		try {
			sheet = await quickAdd(p.slug, currency, reveal);
		} catch {
			goto(`/products/${p.slug}`);
		} finally {
			busy = null;
		}
	}
</script>

{#if shown.length}
	<section class="sugg" class:compact aria-label="You Might Also Like">
		<h3 class="label">You Might Also Like</h3>
		<ul>
			{#each shown as p (p.id)}
				<li>
					<div class="media">
						<a href="/products/{p.slug}" tabindex="-1" aria-hidden="true">
							{#if p.image}<img src={p.image.url} alt="" width={p.image.width} height={p.image.height} loading="lazy" decoding="async" />{/if}
						</a>
						<button
							type="button"
							class="qa"
							aria-label="Quick add {p.title}"
							disabled={busy === p.id || cart.busy}
							onclick={() => quick(p)}><Icon name="bag-plus" size={16} /></button
						>
					</div>
					<a class="t" href="/products/{p.slug}">{p.title}</a>
					<Price price={p.price} compare={p.compare_at} size="sm" off={false} />
				</li>
			{/each}
		</ul>
	</section>
{/if}
<QuickAdd bind:product={sheet} {reveal} />

<style>
	.sugg {
		display: grid;
		gap: 12px;
		min-width: 0;
	}
	h3 {
		margin: 0;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0 0 4px;
		display: grid;
		grid-auto-flow: column;
		grid-auto-columns: 128px;
		gap: 12px;
		overflow-x: auto;
		scroll-snap-type: x mandatory;
		overscroll-behavior-x: contain;
		scrollbar-width: none;
	}
	.compact ul {
		grid-auto-columns: 96px;
		gap: 10px;
	}
	.compact .qa {
		width: 30px;
		height: 30px;
		right: 4px;
		bottom: 4px;
	}
	.compact .t {
		font-size: 11px;
		-webkit-line-clamp: 1;
		line-clamp: 1;
	}
	ul::-webkit-scrollbar {
		display: none;
	}
	li {
		scroll-snap-align: start;
		display: grid;
		gap: 6px;
		align-content: start;
		min-width: 0;
	}
	.media {
		position: relative;
		aspect-ratio: 4 / 5;
		background: var(--grey-1);
		overflow: hidden;
	}
	.media a,
	.media img {
		display: block;
		width: 100%;
		height: 100%;
	}
	.media img {
		object-fit: cover;
	}
	.qa {
		position: absolute;
		right: 6px;
		bottom: 6px;
		width: 34px;
		height: 34px;
		border: 0;
		border-radius: 50%;
		display: grid;
		place-items: center;
		background: var(--white);
		color: var(--ink);
		box-shadow: 0 1px 4px rgb(10 10 10 / 0.18);
		cursor: pointer;
		transition:
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	.qa:hover {
		background: var(--ink);
		color: var(--white);
	}
	.qa:disabled {
		opacity: 0.6;
		cursor: progress;
	}
	.qa:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.t {
		font-size: 12px;
		font-weight: 500;
		line-height: 1.35;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
</style>
