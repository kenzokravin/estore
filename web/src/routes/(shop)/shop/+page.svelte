<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import ProductGrid from '$lib/components/ProductGrid.svelte';

	let { data } = $props();

	function setParam(k: string, v: string) {
		const u = new URL(page.url);
		if (v) u.searchParams.set(k, v);
		else u.searchParams.delete(k);
		u.searchParams.delete('page');
		goto(u.pathname + u.search, { keepFocus: true, noScroll: true });
	}
</script>

<Seo
	title={data.q ? `Search: ${data.q}` : 'Shop All'}
	description="Technical fishing shirts, coastal apparel and dry bags. Designed and tested on Australian water."
	canonical="/shop"
	noindex={!!data.q}
/>

<PageHead kicker="Shop" title={data.q ? `“${data.q}”` : 'Shop All'} lede={data.q ? `${data.list.total} results` : null} />

<div class="wrap">
	<div class="bar">
		<nav class="chips" aria-label="Filter by collection">
			<button class:on={!data.collection} onclick={() => setParam('collection', '')}>All</button>
			{#each data.collections as c (c.slug)}
				<button class:on={data.collection === c.slug} onclick={() => setParam('collection', c.slug)}>{c.title}</button>
			{/each}
		</nav>
		<div class="right">
			<span class="label">{data.list.total} Products</span>
			<label class="sort">
				<span class="visually-hidden">Sort</span>
				<select value={data.sort} onchange={(e) => setParam('sort', e.currentTarget.value)}>
					<option value="">Featured</option>
					<option value="new">Newest</option>
					<option value="price_asc">Price: Low–High</option>
					<option value="price_desc">Price: High–Low</option>
				</select>
			</label>
		</div>
	</div>

	{#if data.list.items.length}
		<ProductGrid products={data.list.items} />
	{:else}
		<p class="empty">Nothing found. <a href="/shop">Clear filters</a>.</p>
	{/if}
</div>

<style>
	.bar {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 16px;
		flex-wrap: wrap;
		padding: 14px 0;
		margin-bottom: 32px;
		border-top: var(--rule-ink);
		border-bottom: var(--rule);
	}
	.chips {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
	}
	.chips button {
		height: 34px;
		padding: 0 14px;
		border: var(--rule);
		background: var(--white);
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		cursor: pointer;
		transition:
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease),
			border-color var(--dur-fast) var(--ease);
	}
	.chips button:hover {
		border-color: var(--ink);
	}
	.chips button.on {
		background: var(--ink);
		color: var(--white);
		border-color: var(--ink);
	}
	.right {
		display: flex;
		gap: 20px;
		align-items: center;
	}
	.sort select {
		height: 34px;
		border: var(--rule);
		background: var(--white);
		padding: 0 10px;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.empty {
		padding: 64px 0;
		color: var(--grey-2);
	}
	.empty a {
		text-decoration: underline;
	}
</style>
