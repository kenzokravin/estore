<script lang="ts">
	import { page } from '$app/state';
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import Catalog from '$lib/components/Catalog.svelte';
	import { activeCount } from '$lib/filters';

	let { data } = $props();
	const q = $derived(data.filters.q);
	// Filtered/sorted/paged variants are duplicates of /shop for search engines.
	const filtered = $derived(!!q || activeCount(data.filters) > 0 || page.url.searchParams.has('sort'));
</script>

<Seo
	title={q ? `Search: ${q}` : 'Shop All'}
	description="Technical fishing shirts, coastal apparel and dry bags. Designed and tested on Australian water."
	canonical="/shop"
	noindex={filtered}
/>

<PageHead kicker="Shop" title={q ? `“${q}”` : 'Shop All'} lede={q ? `${data.list.total} results` : null} />

<div class="wrap">
	<Catalog list={data.list} filters={data.filters} currency={data.currency} />
</div>
