<script lang="ts">
	import { page } from '$app/state';
	import { goto, afterNavigate } from '$app/navigation';
	import { fade } from 'svelte/transition';
	import { prefersReducedMotion } from 'svelte/motion';
	import type { ProductList, ProductSummary } from '$lib/types';
	import { call } from '$lib/client';
	import Icon from './Icon.svelte';
	import ProductGrid from './ProductGrid.svelte';

	// Full-page search (PLAN 64): trending searches + a random pick when empty, live results as you type.
	// Opens with a fade; closing snaps shut. Enter goes to /shop?q=.
	let { open = $bindable(false), onclose }: { open?: boolean; onclose?: () => void } = $props();

	let q = $state('');
	let input = $state<HTMLInputElement | null>(null);
	let trending = $state<string[]>([]);
	let picks = $state<ProductSummary[]>([]);
	let results = $state<ProductList | null>(null);
	let loading = $state(false);

	const cur = () => (page.data.currency ? `currency=${encodeURIComponent(page.data.currency)}` : '');
	const term = $derived(q.trim());
	const dur = $derived(prefersReducedMotion.current ? 0 : 150);

	function close() {
		open = false;
		onclose?.();
	}
	afterNavigate(() => {
		if (open) close();
	});

	/** Fisher–Yates; the pick changes every time the overlay opens. */
	function shuffle<T>(a: T[]): T[] {
		const b = [...a];
		for (let i = b.length - 1; i > 0; i--) {
			const j = Math.floor(Math.random() * (i + 1));
			[b[i], b[j]] = [b[j], b[i]];
		}
		return b;
	}

	async function prime() {
		const [t, list] = await Promise.allSettled([
			call<{ terms: string[] }>('GET', '/api/search/trending'),
			call<ProductList>('GET', `/api/products?per_page=48&${cur()}`)
		]);
		const all = list.status === 'fulfilled' ? list.value.items : [];
		picks = shuffle(all).slice(0, 8);
		const terms = t.status === 'fulfilled' ? t.value.terms : [];
		// Not enough real searches yet → suggest product titles so the row is never empty.
		trending = terms.length >= 4 ? terms : [...terms, ...shuffle(all.map((p) => p.title.toLowerCase())).filter((x) => !terms.includes(x))].slice(0, 6);
	}

	// Open: focus, lock scroll, Esc closes, (re)shuffle the picks.
	$effect(() => {
		if (!open) return;
		input?.focus();
		prime();
		const prev = document.body.style.overflow;
		document.body.style.overflow = 'hidden';
		const onKey = (e: KeyboardEvent) => e.key === 'Escape' && close();
		document.addEventListener('keydown', onKey);
		return () => {
			document.body.style.overflow = prev;
			document.removeEventListener('keydown', onKey);
		};
	});

	// Live results, debounced; stale responses are dropped.
	let seq = 0;
	$effect(() => {
		const t = term;
		if (t.length < 2) {
			results = null;
			loading = false;
			return;
		}
		loading = true;
		const n = ++seq;
		const timer = setTimeout(async () => {
			try {
				const r = await call<ProductList>('GET', `/api/products?q=${encodeURIComponent(t)}&per_page=8&${cur()}`);
				if (n === seq) results = r;
			} catch {
				if (n === seq) results = { items: [], total: 0 };
			} finally {
				if (n === seq) loading = false;
			}
		}, 200);
		return () => clearTimeout(timer);
	});

	function submit(e: SubmitEvent) {
		e.preventDefault();
		if (term) goto(`/shop?q=${encodeURIComponent(term)}`);
	}
</script>

{#if open}
	<div class="ov" role="dialog" aria-modal="true" aria-label="Search" in:fade={{ duration: dur }}>
		<div class="top wrap wide">
			<form class="pill" role="search" onsubmit={submit}>
				<label class="visually-hidden" for="ov-search">Search products</label>
				<Icon name="search" size={18} />
				<input
					id="ov-search"
					bind:this={input}
					bind:value={q}
					type="search"
					placeholder="Looking for something?"
					autocomplete="off"
					enterkeyhint="search"
					maxlength="100"
				/>
				{#if q}<button type="button" class="clear label" onclick={() => ((q = ''), input?.focus())}>Clear</button>{/if}
			</form>
			<button type="button" class="x" aria-label="Close search" onclick={close}><Icon name="close" size={20} /></button>
		</div>

		<div class="body wrap wide">
			{#if term.length >= 2}
				<div class="head">
					<h2 class="label" aria-live="polite">
						{#if loading && !results}Searching…{:else if results?.total}{results.total} {results.total === 1 ? 'Result' : 'Results'}{:else}No Results For “{term}”{/if}
					</h2>
					{#if results?.total}<a class="all label" href="/shop?q={encodeURIComponent(term)}">View All Results</a>{/if}
				</div>
				{#if results?.items.length}
					<ProductGrid products={results.items} />
				{:else if results && trending.length}
					<p class="label sub">Try One Of These</p>
					<ul class="chips">
						{#each trending as t (t)}<li><a href="/shop?q={encodeURIComponent(t)}">{t}</a></li>{/each}
					</ul>
				{/if}
			{:else}
				{#if trending.length}
					<h2 class="label">Trending Searches</h2>
					<ul class="chips">
						{#each trending as t (t)}<li><a href="/shop?q={encodeURIComponent(t)}"><Icon name="search" size={13} />{t}</a></li>{/each}
					</ul>
				{/if}
				{#if picks.length}
					<h2 class="label">You Might Like</h2>
					<ProductGrid products={picks} />
				{/if}
			{/if}
		</div>
	</div>
{/if}

<style>
	.ov {
		position: fixed;
		inset: 0;
		z-index: 70;
		overflow-y: auto;
		overscroll-behavior: contain;
		background: var(--white);
		color: var(--ink);
	}
	.top {
		position: sticky;
		top: 0;
		z-index: 1;
		display: flex;
		align-items: center;
		gap: 12px;
		padding-block: 14px;
		background: var(--white);
		border-bottom: 1px solid var(--grey-3);
	}
	.pill {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 12px;
		height: 48px;
		padding: 0 20px;
		border-radius: 999px;
		background: var(--grey-1);
		color: var(--grey-2);
	}
	.pill:focus-within {
		box-shadow: 0 0 0 2px var(--accent);
		color: var(--ink);
	}
	.pill input {
		flex: 1;
		min-width: 0;
		height: 100%;
		border: 0;
		outline: none;
		background: none;
		padding: 0;
		font: inherit;
		font-size: 17px;
		color: var(--ink);
	}
	.pill input::placeholder {
		color: var(--grey-2);
	}
	.pill input::-webkit-search-cancel-button {
		-webkit-appearance: none;
	}
	.clear {
		border: 0;
		background: none;
		padding: 0;
		color: var(--grey-2);
		cursor: pointer;
	}
	.clear:hover {
		color: var(--ink);
	}
	.x {
		flex: none;
		display: grid;
		place-items: center;
		width: 48px;
		height: 48px;
		border: 0;
		border-radius: 50%;
		background: none;
		color: var(--ink);
		cursor: pointer;
		transition: background var(--dur-fast) var(--ease);
	}
	.x:hover {
		background: var(--grey-1);
	}
	.x:focus-visible,
	.chips a:focus-visible,
	.all:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.body {
		padding-block: 28px 64px;
	}
	h2.label {
		margin: 0 0 14px;
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 16px;
		margin-bottom: 14px;
	}
	.head h2.label {
		margin: 0;
	}
	.all {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.sub {
		margin: 24px 0 12px;
	}
	.chips {
		list-style: none;
		margin: 0 0 40px;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}
	.chips a {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		height: 36px;
		padding: 0 16px;
		border-radius: 999px;
		background: var(--grey-1);
		font-size: 14px;
		text-transform: capitalize;
		transition: background var(--dur-fast) var(--ease);
	}
	.chips a:hover {
		background: color-mix(in srgb, var(--grey-1), var(--ink) 8%);
	}
	@media (max-width: 600px) {
		.top {
			padding-block: 10px;
			gap: 4px;
		}
		.pill {
			height: 44px;
			padding: 0 16px;
		}
		.pill input {
			font-size: 16px; /* ≥16px stops iOS zooming on focus */
		}
		.x {
			width: 44px;
			height: 44px;
		}
	}
</style>
