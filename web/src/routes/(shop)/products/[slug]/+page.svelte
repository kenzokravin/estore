<script lang="ts">
	import { page } from '$app/state';
	import Seo from '$lib/components/Seo.svelte';
	import Price from '$lib/components/Price.svelte';
	import ProductGrid from '$lib/components/ProductGrid.svelte';
	import Gallery from '$lib/components/Gallery.svelte';
	import Modal from '$lib/components/Modal.svelte';
	import SizeChart from '$lib/components/SizeChart.svelte';
	import ProductTabs from '$lib/components/ProductTabs.svelte';
	import { cart } from '$lib/cart.svelte';
	import OptionPicker from '$lib/components/OptionPicker.svelte';
	import { isColourOption } from '$lib/colours';
	import { SITE, abs } from '$lib/site';

	let { data } = $props();
	const p = $derived(data.product);

	let selected = $state<Record<string, string>>({});
	let adding = $state(false);
	let addError = $state<string | null>(null);
	let slide = $state(0);
	let lightbox = $state(false);
	let chartOpen = $state(false);

	// Reset when navigating between products; preselect single-value options.
	$effect.pre(() => {
		const init: Record<string, string> = {};
		for (const o of p.options) if (o.values.length === 1) init[o.name] = o.values[0];
		selected = init;
		addError = null;
		slide = 0;
	});

	const complete = $derived(p.options.every((o) => selected[o.name]));
	const variant = $derived(
		complete ? (p.variants.find((v) => p.options.every((o) => v.options[o.name] === selected[o.name])) ?? null) : null
	);
	const shown = $derived(variant ?? p.variants[0]);
	// Picking a colour jumps the gallery to that colour's first photo, when one is tagged (PLAN 71).
	const colourName = $derived(p.options.find((o) => isColourOption(o.name))?.name ?? null);
	const pickedColour = $derived(colourName ? selected[colourName] : undefined);
	$effect(() => {
		if (!pickedColour) return;
		const i = p.images.findIndex((im) => im.colour === pickedColour);
		if (i >= 0) slide = i;
	});
	// The size-like option (first non-colour) carries the Size Chart link.
	const sizeOption = $derived(p.options.find((o) => !isColourOption(o.name))?.name ?? null);
	// Whole units: the threshold is AUD, so other currencies show a rounded equivalent.
	const freeShipping = $derived.by(() => {
		const m = page.data.settings?.free_shipping_threshold;
		if (!m) return '$150';
		const minor = m.currency === 'JPY' || m.currency === 'KRW' ? 1 : 100;
		return m.formatted.replace(/[\d,.]+/, Math.round(m.amount / minor).toLocaleString('en-AU'));
	});

	async function add() {
		if (!variant) return;
		adding = true;
		addError = null;
		try {
			await cart.add(variant.id, 1);
		} catch {
			addError = cart.error ?? 'Could not add to cart.';
		} finally {
			adding = false;
		}
	}

	const plain = (html: string) => html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ').trim();

	const jsonld = $derived([
		{
			'@context': 'https://schema.org',
			'@type': 'Product',
			name: p.title,
			description: p.seo.description || plain(p.description_html),
			image: p.images.map((i) => abs(i.url)),
			sku: p.variants[0]?.sku,
			brand: { '@type': 'Brand', name: SITE.name },
			url: abs(`/products/${p.slug}`),
			additionalProperty: p.specs.map((s) => ({ '@type': 'PropertyValue', name: s.key, value: s.value })),
			offers: {
				'@type': 'AggregateOffer',
				priceCurrency: p.price.currency,
				lowPrice: Math.min(...p.variants.map((v) => v.price.amount)) / (['JPY', 'KRW'].includes(p.price.currency) ? 1 : 100),
				highPrice: Math.max(...p.variants.map((v) => v.price.amount)) / (['JPY', 'KRW'].includes(p.price.currency) ? 1 : 100),
				offerCount: p.variants.length,
				availability: p.variants.some((v) => v.in_stock) ? 'https://schema.org/InStock' : 'https://schema.org/OutOfStock',
				offers: p.variants.map((v) => ({
					'@type': 'Offer',
					sku: v.sku,
					...(v.gtin ? { gtin: v.gtin } : {}),
					name: Object.values(v.options).join(' / '),
					price: v.price.amount / (['JPY', 'KRW'].includes(v.price.currency) ? 1 : 100),
					priceCurrency: v.price.currency,
					availability: v.in_stock ? 'https://schema.org/InStock' : 'https://schema.org/OutOfStock',
					itemCondition: 'https://schema.org/NewCondition',
					url: abs(`/products/${p.slug}`)
				}))
			}
		},
		{
			'@context': 'https://schema.org',
			'@type': 'BreadcrumbList',
			itemListElement: [
				{ '@type': 'ListItem', position: 1, name: SITE.name, item: SITE.url },
				{ '@type': 'ListItem', position: 2, name: 'Shop', item: abs('/shop') },
				{ '@type': 'ListItem', position: 3, name: p.title, item: abs(`/products/${p.slug}`) }
			]
		}
	]);
</script>

<Seo title={p.seo.title || p.title} description={p.seo.description || plain(p.description_html).slice(0, 160)} image={p.seo.og_image ?? p.image?.url} type="product" {jsonld} />

<div class="pdp wrap wide">
	<nav class="crumbs label" aria-label="Breadcrumb">
		<a href="/shop">Shop</a>
		{#if p.collections[0]}<span aria-hidden="true">/</span><a href="/collections/{p.collections[0].slug}">{p.collections[0].title}</a>{/if}
		<span aria-hidden="true">/</span><span aria-current="page">{p.title}</span>
	</nav>

	<div class="layout">
		<div class="media">
			{#if p.images.length}
				<Gallery images={p.images} title={p.title} bind:index={slide} onopen={() => (lightbox = true)} />
			{/if}
		</div>

		<aside class="info">
			<div class="sticky">
				<div class="title">
					<h1>{p.title}</h1>
					{#if p.subtitle}<p class="label">{p.subtitle}</p>{/if}
				</div>
				<Price price={shown.price} compare={shown.compare_at} size="lg" />

				<OptionPicker
					options={p.options}
					variants={p.variants}
					bind:selected
					chartFor={p.size_chart ? sizeOption : null}
					onchart={() => (chartOpen = true)}
				/>

				<div class="buy">
					<button class="btn block add" onclick={add} disabled={!variant || !variant.in_stock || adding}>
						{#if !complete}Select {p.options.find((o) => !selected[o.name])?.name}
						{:else if variant && !variant.in_stock}Sold Out
						{:else if adding}Adding…
						{:else}Add To Cart · {shown.price.formatted}{/if}
					</button>
					{#if variant?.in_stock && variant.stock <= 3}<p class="low label" role="status">Only {variant.stock} Left</p>{/if}
					{#if addError}<p class="notice err" role="alert">{addError}</p>{/if}
				</div>

				<ProductTabs product={p} {freeShipping} stacked />

				<ul class="usp label">
					<li>Free AU shipping over {freeShipping}</li>
					<li>30-day returns</li>
					<li>Afterpay available</li>
				</ul>

				{#if variant}<p class="sku label">SKU {variant.sku}</p>{/if}
			</div>
		</aside>
	</div>

</div>

{#if data.related.length}
	<section class="section wrap wide rel" aria-labelledby="rel">
		<h2 id="rel" class="rel-title">You May Also Like</h2>
		<ProductGrid products={data.related} cols={4} />
	</section>
{/if}

{#if p.size_chart}
	<Modal bind:open={chartOpen} label={p.size_chart.name ? `Size Chart — ${p.size_chart.name}` : 'Size Chart'}>
		<SizeChart chart={p.size_chart} caption="{p.title} size chart" />
		<p class="modal-note">Measurements are taken flat and may vary by ±1 cm. Between sizes? Size up for a relaxed fit.</p>
	</Modal>
{/if}

<Modal bind:open={lightbox} label="{p.title} images" variant="full">
	<Gallery images={p.images} title={p.title} bind:index={slide} mode="lightbox" />
</Modal>

<style>
	.crumbs {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
		padding: 16px 0;
	}
	.crumbs a:hover {
		color: var(--ink);
	}
	.layout {
		display: grid;
		grid-template-columns: minmax(0, 1.15fr) minmax(340px, 1fr);
		gap: clamp(24px, 4vw, 72px);
		align-items: start;
	}
	.sticky {
		position: sticky;
		top: calc(var(--header-h) + 24px);
		display: grid;
		gap: 22px;
	}
	.title h1 {
		font-size: clamp(32px, 3.6vw, 56px);
		margin-bottom: 10px;
	}
	.title .label {
		margin: 0;
	}
	.buy {
		display: grid;
		gap: 10px;
	}
	.add {
		height: 56px;
	}
	.low {
		margin: 0;
		color: var(--ink);
	}
	.usp {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 6px;
	}
	.usp li::before {
		content: '— ';
	}
	.sku {
		margin: 0;
	}
	.rel {
		padding-top: clamp(56px, 7vw, 104px);
		padding-bottom: 0;
	}
	.rel-title {
		margin-bottom: 32px;
		padding-bottom: 20px;
	}
	.modal-note {
		margin: 16px 0 0;
		font-size: 13px;
		color: var(--grey-2);
	}

	@media (max-width: 900px) {
		.layout {
			grid-template-columns: 1fr;
		}
		.sticky {
			position: static;
		}
		.crumbs {
			padding: 12px 0;
		}
	}
</style>
