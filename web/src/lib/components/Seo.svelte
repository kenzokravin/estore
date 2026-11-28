<script lang="ts">
	import { page } from '$app/state';
	import { SITE, abs } from '$lib/site';

	let {
		title,
		description = SITE.description,
		image = '/placeholders/placeholder3.jpg',
		type = 'website',
		canonical,
		noindex = false,
		jsonld = []
	}: {
		title?: string;
		description?: string;
		image?: string | null;
		type?: 'website' | 'article' | 'product';
		canonical?: string;
		noindex?: boolean;
		jsonld?: Record<string, unknown>[];
	} = $props();

	const fullTitle = $derived(title ? `${title} | ${SITE.name}` : `${SITE.name} — ${SITE.tagline}`);
	const url = $derived(abs(canonical ?? page.url.pathname));
	const img = $derived(image ? abs(image) : null);
	const ld = $derived(
		jsonld.map((j) => `<script type="application/ld+json">${JSON.stringify(j).replace(/</g, '\\u003c').replace(/>/g, '\\u003e').replace(/&/g, '\\u0026')}</` + 'script>')
	);
</script>

<svelte:head>
	<title>{fullTitle}</title>
	<meta name="description" content={description} />
	<link rel="canonical" href={url} />
	{#if noindex}<meta name="robots" content="noindex,nofollow" />{/if}
	<meta property="og:site_name" content={SITE.name} />
	<meta property="og:locale" content={SITE.locale} />
	<meta property="og:type" content={type === 'product' ? 'product' : type} />
	<meta property="og:title" content={fullTitle} />
	<meta property="og:description" content={description} />
	<meta property="og:url" content={url} />
	{#if img}<meta property="og:image" content={img} />{/if}
	<meta name="twitter:card" content={img ? 'summary_large_image' : 'summary'} />
	<meta name="twitter:title" content={fullTitle} />
	<meta name="twitter:description" content={description} />
	{#if img}<meta name="twitter:image" content={img} />{/if}
	{#each ld as tag, i (i)}{@html tag}{/each}
</svelte:head>
