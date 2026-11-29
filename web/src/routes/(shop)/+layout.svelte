<script lang="ts">
	import { page } from '$app/state';
	import { onMount } from 'svelte';
	import Header from '$lib/components/Header.svelte';
	import Footer from '$lib/components/Footer.svelte';
	import NewsletterPopup from '$lib/components/NewsletterPopup.svelte';
	import CartDrawer from '$lib/components/CartDrawer.svelte';
	import { cart } from '$lib/cart.svelte';
	import { trackVisit } from '$lib/attribution';
	import PausePage from '$lib/components/PausePage.svelte';
	import AnnouncementBars from '$lib/components/AnnouncementBars.svelte';

	let { data, children } = $props();

	onMount(() => {
		trackVisit(page.url);
		if (!data.paused) cart.load();
	});
</script>

{#if data.paused}
	<PausePage pause={data.settings.pause} />
{:else}
	{#if data.pausePreview}
		<p class="preview" role="status">Store Paused — Only Admins Can See The Shop. Shoppers See The Holding Page.</p>
	{/if}
	<a class="skip" href="#main">Skip To Content</a>
	<AnnouncementBars bars={data.settings.banners ?? []} />
	<Header currency={data.currency} sale={data.sale} />
	<main id="main">{@render children()}</main>
	<Footer settings={data.settings} currency={data.currency} community={page.url.pathname !== '/'} />
	<CartDrawer />
	<NewsletterPopup />
{/if}

<style>
	.skip {
		position: absolute;
		left: 8px;
		top: -48px;
		z-index: 100;
		background: var(--ink);
		color: var(--white);
		padding: 10px 14px;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 12px;
		transition: top var(--dur-fast) var(--ease);
	}
	.skip:focus {
		top: 8px;
	}
	.preview {
		margin: 0;
		padding: 8px 16px;
		background: var(--ink);
		color: var(--white);
		text-align: center;
		font-size: 11px;
		font-weight: 600;
		letter-spacing: 0.1em;
		text-transform: uppercase;
	}
</style>
