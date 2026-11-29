<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import Catalog from '$lib/components/Catalog.svelte';
	import { activeCount } from '$lib/filters';
	import { page } from '$app/state';
	import { SITE, abs } from '$lib/site';

	let { data } = $props();
	const c = $derived(data.collection);

	const jsonld = $derived([
		{
			'@context': 'https://schema.org',
			'@type': 'CollectionPage',
			name: c.title,
			description: c.description ?? undefined,
			url: abs(`/collections/${c.slug}`),
			mainEntity: {
				'@type': 'ItemList',
				itemListElement: c.products.map((p, i) => ({ '@type': 'ListItem', position: i + 1, url: abs(`/products/${p.slug}`), name: p.title }))
			}
		},
		{
			'@context': 'https://schema.org',
			'@type': 'BreadcrumbList',
			itemListElement: [
				{ '@type': 'ListItem', position: 1, name: SITE.name, item: SITE.url },
				{ '@type': 'ListItem', position: 2, name: 'Collections', item: abs('/collections') },
				{ '@type': 'ListItem', position: 3, name: c.title, item: abs(`/collections/${c.slug}`) }
			]
		}
	]);
</script>

<Seo
	title={c.title}
	description={c.description ?? `Shop the Southstar ${c.title} collection.`}
	image={c.hero?.url}
	canonical="/collections/{c.slug}"
	noindex={activeCount(data.filters) > 0 || page.url.searchParams.has('sort')}
	{jsonld}
/>

<PageHead wide kicker="Collection" title={c.title} lede={c.description} />

<div class="wrap wide">
	<Catalog list={data.list} filters={data.filters} currency={data.currency} hideCollections />
</div>
