<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import ProductGrid from '$lib/components/ProductGrid.svelte';
	import Star from '$lib/components/Star.svelte';

	let { data } = $props();
	const ends = $derived(
		data.active.ends_at
			? new Date(data.active.ends_at).toLocaleString('en-AU', { timeZone: 'Australia/Sydney', weekday: 'long', day: 'numeric', month: 'long', hour: 'numeric', minute: '2-digit' })
			: null
	);
</script>

<Seo title="Sale" description="Southstar sale — technical coastal apparel and gear, reduced for a limited time." canonical="/sale" noindex={!data.active.live} />

<PageHead kicker="Limited Time" title="Sale" lede={data.active.live ? (data.active.banner_text ?? null) : 'No sale is running right now.'}>
	{#if ends}<p class="ends label"><span class="star"><Star /></span> Ends {ends} AEST</p>{/if}
</PageHead>

<div class="wrap">
	<div class="bar"><span class="label">{data.list.total} Products Reduced</span></div>
	{#if data.list.items.length}
		<ProductGrid products={data.list.items} />
	{:else}
		<p class="empty">Nothing on sale right now. <a href="/shop">Shop all</a> or join the community to hear about the next one.</p>
	{/if}
</div>

<style>
	.ends {
		margin-top: 20px;
		color: var(--accent);
	}
	.star {
		color: var(--accent);
	}
	.bar {
		padding: 14px 0;
		margin-bottom: 32px;
		border-top: var(--rule-ink);
		border-bottom: var(--rule);
	}
	.empty {
		color: var(--grey-2);
		padding: 48px 0;
	}
	.empty a {
		color: var(--ink);
		text-decoration: underline;
	}
</style>
