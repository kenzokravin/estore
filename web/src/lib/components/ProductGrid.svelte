<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import type { Product, ProductSummary } from '$lib/types';
	import { quickAdd } from '$lib/quickadd';
	import ProductCard from './ProductCard.svelte';
	import QuickAdd from './QuickAdd.svelte';
	import Icon from './Icon.svelte';
	let {
		products,
		cols = 3,
		carousel = false,
		label = 'Products',
		tight = false
	}: {
		products: ProductSummary[];
		cols?: 3 | 4;
		/** one swipeable row with arrow buttons */
		carousel?: boolean;
		label?: string;
		/** listing pages: narrow gutters, tall row gaps (PLAN 69) */
		tight?: boolean;
	} = $props();

	let busy = $state<string | null>(null);
	let sheet = $state<Product | null>(null);

	/** One buyable variant → straight to cart. A size/colour choice (or sold out) → sheet. Errors → product page. */
	async function quick(p: ProductSummary) {
		busy = p.id;
		try {
			sheet = await quickAdd(p.slug, page.data.currency);
		} catch {
			goto(`/products/${p.slug}`);
		} finally {
			busy = null;
		}
	}

	// Carousel: arrows page by ~one viewport of cards with a short eased glide (250ms; always animates — PLAN 10).
	let track = $state<HTMLUListElement | null>(null);
	let atStart = $state(true);
	let atEnd = $state(false);
	function edges() {
		if (!track) return;
		atStart = track.scrollLeft <= 2;
		atEnd = track.scrollLeft + track.clientWidth >= track.scrollWidth - 2;
	}
	$effect(() => {
		void products.length;
		edges();
	});
	let glide = 0; // newest glide wins; a quick second click restarts from the current position
	function step(dir: -1 | 1) {
		if (!track) return;
		const id = ++glide;
		const el = track;
		// Aim at a real card edge (gaps differ by breakpoint) so re-enabling snap at the end never jumps.
		const cards = [...el.querySelectorAll<HTMLLIElement>(':scope > li')];
		if (!cards.length) return;
		const base = cards[0].offsetLeft;
		const pos = (i: number) => cards[i].offsetLeft - base;
		const perPage = Math.max(1, Math.floor(el.clientWidth / cards[0].offsetWidth));
		const from = el.scrollLeft;
		let cur = 0;
		while (cur + 1 < cards.length && pos(cur + 1) <= from + 2) cur++;
		const next = Math.max(0, Math.min(cards.length - 1, cur + dir * perPage));
		const to = Math.max(0, Math.min(el.scrollWidth - el.clientWidth, pos(next)));
		const t0 = performance.now();
		const ms = 250;
		el.style.scrollSnapType = 'none'; // snapping fights a scripted scroll
		const tick = (now: number) => {
			if (id !== glide) return;
			const k = Math.min(1, (now - t0) / ms);
			el.scrollLeft = from + (to - from) * (1 - Math.pow(1 - k, 3));
			if (k < 1) requestAnimationFrame(tick);
			else el.style.scrollSnapType = '';
		};
		requestAnimationFrame(tick);
	}
</script>

{#if carousel}
	<div class="car" role="region" aria-label={label}>
		<ul class="track" bind:this={track} onscroll={edges}>
			{#each products as p, i (p.id)}
				<li><ProductCard product={p} eager={i < 2} onquick={quick} quickBusy={busy === p.id} /></li>
			{/each}
		</ul>
		<button type="button" class="arrow prev" aria-label="Previous products" disabled={atStart} onclick={() => step(-1)}><Icon name="arrow" size={18} /></button>
		<button type="button" class="arrow next" aria-label="Next products" disabled={atEnd} onclick={() => step(1)}><Icon name="arrow" size={18} /></button>
	</div>
{:else}
	<ul class="grid c{cols}" class:tight>
		{#each products as p, i (p.id)}
			<li><ProductCard product={p} eager={i < 2} onquick={quick} quickBusy={busy === p.id} /></li>
		{/each}
	</ul>
{/if}
<QuickAdd bind:product={sheet} />

<style>
	.grid {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 40px 16px;
		grid-template-columns: repeat(2, minmax(0, 1fr));
	}
	@media (min-width: 1024px) {
		.c4 {
			grid-template-columns: repeat(4, minmax(0, 1fr));
		}
		.c3 {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
	}
	@media (min-width: 2000px) {
		.c4 {
			grid-template-columns: repeat(5, minmax(0, 1fr));
		}
	}
	/* Catalog view (PLAN 69, after Vibram's PLP): tight 8px gutters, tall rows; card text stacks —
	   sentence-case title (regular weight, not uppercase), small descriptor, then the price. */
	.grid.tight {
		gap: 88px 8px;
	}
	.grid.tight :global(.meta) {
		flex-direction: column;
		align-items: flex-start;
		gap: 18px;
		padding: 22px 8px 0;
	}
	.grid.tight :global(.meta .gender) {
		display: block;
	}
	.grid.tight :global(.meta h3) {
		font-size: 22px;
		font-weight: 400;
		text-transform: none;
		letter-spacing: -0.005em;
		line-height: 1.25;
		margin-bottom: 8px;
	}
	@media (max-width: 600px) {
		.grid.tight {
			gap: 48px 8px;
		}
		.grid.tight :global(.meta) {
			gap: 12px;
			padding: 14px 4px 0;
		}
		.grid.tight :global(.meta h3) {
			font-size: 17px;
			margin-bottom: 4px;
		}
	}
	@media (max-width: 420px) {
		.grid {
			gap: 32px 10px;
		}
	}

	.car {
		position: relative;
		container-type: inline-size; /* arrows centre on the card images via cqw */
	}
	.track {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-auto-flow: column;
		/* ~4.3 cards on desktop so the next one peeks in; ~1.6 on phones */
		grid-auto-columns: calc((100% - 4 * 16px) / 4.3);
		gap: 16px;
		overflow-x: auto;
		scroll-snap-type: x mandatory;
		overscroll-behavior-x: contain;
		scrollbar-width: none;
	}
	.track::-webkit-scrollbar {
		display: none;
	}
	.track li {
		scroll-snap-align: start;
		min-width: 0;
	}
	@media (max-width: 1023px) {
		.track {
			grid-auto-columns: calc((100% - 2 * 12px) / 2.4);
			gap: 12px;
		}
	}
	@media (max-width: 600px) {
		.track {
			grid-auto-columns: 62%;
			gap: 10px;
		}
	}
	.arrow {
		position: absolute;
		/* centred on the 4:5 image of the cards */
		top: calc((100cqw - 4 * 16px) / 4.3 * 1.25 / 2);
		translate: 0 -50%;
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		border: 0;
		border-radius: 50%;
		background: var(--white);
		color: var(--ink);
		box-shadow: 0 1px 6px rgb(10 10 10 / 0.18);
		cursor: pointer;
		transition:
			opacity var(--dur-fast) var(--ease),
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	.arrow:hover {
		background: var(--ink);
		color: var(--white);
	}
	.arrow:disabled {
		opacity: 0;
		pointer-events: none;
	}
	.arrow:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.prev {
		left: -14px;
	}
	.prev :global(svg) {
		rotate: 180deg;
	}
	.next {
		right: -14px;
	}
	@media (hover: none), (max-width: 1023px) {
		.arrow {
			display: none; /* swipe on touch */
		}
	}
</style>
