<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import ProductGrid from '$lib/components/ProductGrid.svelte';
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

<Seo title={c.title} description={c.description ?? `Shop the Southstar ${c.title} collection.`} image={c.hero?.url} {jsonld} />

<PageHead kicker="Collection" title={c.title} lede={c.description} />

<div class="wrap">
	<div class="bar"><span class="label">{c.products.length} Products</span></div>
	<ProductGrid products={c.products} />
</div>

<style>
	.bar {
		padding: 14px 0;
		margin-bottom: 32px;
		border-top: var(--rule-ink);
		border-bottom: var(--rule);
	}
</style>
