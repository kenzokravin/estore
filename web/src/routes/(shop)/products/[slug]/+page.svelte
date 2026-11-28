<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import Price from '$lib/components/Price.svelte';
	import SpecTable from '$lib/components/SpecTable.svelte';
	import Star from '$lib/components/Star.svelte';
	import ProductGrid from '$lib/components/ProductGrid.svelte';
	import { cart } from '$lib/cart.svelte';
	import { SITE, abs } from '$lib/site';

	let { data } = $props();
	const p = $derived(data.product);

	let selected = $state<Record<string, string>>({});
	let adding = $state(false);
	let addError = $state<string | null>(null);

	// Reset selection when navigating between products; preselect single-value options.
	$effect.pre(() => {
		const init: Record<string, string> = {};
		for (const o of p.options) if (o.values.length === 1) init[o.name] = o.values[0];
		selected = init;
		addError = null;
	});

	const complete = $derived(p.options.every((o) => selected[o.name]));
	const variant = $derived(
		complete ? p.variants.find((v) => p.options.every((o) => v.options[o.name] === selected[o.name])) ?? null : null
	);
	const shown = $derived(variant ?? p.variants[0]);

	function available(name: string, value: string) {
		return p.variants.some(
			(v) => v.in_stock && v.options[name] === value && p.options.every((o) => o.name === name || !selected[o.name] || v.options[o.name] === selected[o.name])
		);
	}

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

<div class="pdp wrap">
	<nav class="crumbs label" aria-label="Breadcrumb">
		<a href="/shop">Shop</a>
		{#if p.collections[0]}<span>/</span><a href="/collections/{p.collections[0].slug}">{p.collections[0].title}</a>{/if}
		<span>/</span><span aria-current="page">{p.title}</span>
	</nav>

	<div class="layout">
		<div class="gallery" aria-label="Product images">
			{#each p.images as img, i (img.url + i)}
				<figure>
					<img
						src={img.url}
						srcset={img.srcset ?? undefined}
						sizes="(min-width: 1024px) 58vw, 100vw"
						alt={img.alt}
						width={img.width}
						height={img.height}
						loading={i === 0 ? 'eager' : 'lazy'}
						fetchpriority={i === 0 ? 'high' : undefined}
					/>
				</figure>
			{/each}
		</div>

		<aside class="info">
			<div class="sticky">
				<div class="title">
					{#if p.featured}<p class="label pick"><Star /> Southstar Pick</p>{/if}
					<h1>{p.title}</h1>
					{#if p.subtitle}<p class="label">{p.subtitle}</p>{/if}
				</div>
				<Price price={shown.price} compare={shown.compare_at} size="lg" />

				{#each p.options as o (o.name)}
					<fieldset class="opt">
						<legend class="label">{o.name}{#if selected[o.name]}: <span class="cur">{selected[o.name]}</span>{/if}</legend>
						<div class="vals">
							{#each o.values as v (v)}
								<label class:on={selected[o.name] === v} class:oos={!available(o.name, v)}>
									<input type="radio" name={o.name} value={v} bind:group={selected[o.name]} />
									<span>{v}</span>
								</label>
							{/each}
						</div>
					</fieldset>
				{/each}

				<button class="btn block add" onclick={add} disabled={!variant || !variant.in_stock || adding}>
					{#if !complete}Select {p.options.find((o) => !selected[o.name])?.name}
					{:else if variant && !variant.in_stock}Sold Out
					{:else if adding}Adding…
					{:else}Add To Cart · {shown.price.formatted}{/if}
				</button>
				{#if addError}<p class="notice err" role="alert">{addError}</p>{/if}

				<ul class="usp label">
					<li>Free AU shipping over $150</li>
					<li>30-day returns</li>
					<li>Afterpay available</li>
				</ul>

				{#if variant}<p class="sku label">SKU {variant.sku}</p>{/if}

				<details open>
					<summary>Description</summary>
					<div class="prose desc">{@html p.description_html}</div>
				</details>
				{#if p.specs.length}
					<details open>
						<summary>Specifications</summary>
						<SpecTable specs={p.specs} />
					</details>
				{/if}
				<details>
					<summary>Shipping & Returns</summary>
					<p class="small">Australia-wide via Australia Post. Standard $9.95, free over $150. Express $14.95. Returns within 30 days — start from your account. Ordering from overseas? <a href="/contact?topic=international">Contact us</a>.</p>
				</details>
			</div>
		</aside>
	</div>
</div>

{#if data.related.length}
	<section class="section wrap" aria-labelledby="rel">
		<h2 id="rel" class="rel-title">You May Also Like</h2>
		<ProductGrid products={data.related} />
	</section>
{/if}

<style>
	.crumbs {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
		padding: 20px 0;
	}
	.crumbs a:hover {
		color: var(--ink);
	}
	.layout {
		display: grid;
		grid-template-columns: minmax(0, 1.45fr) minmax(320px, 1fr);
		gap: clamp(24px, 4vw, 72px);
	}
	.gallery {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 8px;
	}
	.gallery figure {
		margin: 0;
		background: var(--grey-1);
		aspect-ratio: 4 / 5;
		overflow: hidden;
	}
	.gallery figure:first-child {
		grid-column: 1 / -1;
		aspect-ratio: 4 / 3;
	}
	.gallery figure:nth-child(even):last-child {
		grid-column: 1 / -1;
		aspect-ratio: 4 / 3;
	}
	.gallery img {
		width: 100%;
		height: 100%;
		object-fit: cover;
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
	.pick {
		color: var(--accent);
		margin-bottom: 12px;
	}
	.opt {
		border: 0;
		margin: 0;
		padding: 0;
	}
	.opt legend {
		margin-bottom: 10px;
		padding: 0;
	}
	.opt .cur {
		color: var(--ink);
	}
	.vals {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.vals label {
		position: relative;
		min-width: 52px;
		height: 44px;
		padding: 0 14px;
		display: grid;
		place-items: center;
		border: var(--rule);
		font-family: var(--font-mono);
		font-size: 12px;
		cursor: pointer;
		transition:
			border-color var(--dur-fast) var(--ease),
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	.vals label:hover {
		border-color: var(--ink);
	}
	.vals label.on {
		background: var(--ink);
		color: var(--white);
		border-color: var(--ink);
	}
	.vals label.oos span {
		text-decoration: line-through;
		color: var(--grey-2);
	}
	.vals label.on.oos span {
		color: var(--grey-3);
	}
	.vals input {
		position: absolute;
		opacity: 0;
		inset: 0;
		margin: 0;
		cursor: pointer;
	}
	.vals label:has(input:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.add {
		height: 56px;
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
	details {
		border-top: var(--rule-ink);
	}
	summary {
		list-style: none;
		cursor: pointer;
		padding: 16px 0;
		font-family: var(--font-mono);
		font-size: 12px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		display: flex;
		justify-content: space-between;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	summary::after {
		content: '+';
	}
	details[open] summary::after {
		content: '−';
	}
	.desc {
		font-size: 15px;
		padding-bottom: 16px;
	}
	.small {
		font-size: 14px;
		color: #3a3a38;
	}
	.small a {
		text-decoration: underline;
	}
	.rel-title {
		margin-bottom: 32px;
		padding-bottom: 20px;
		border-bottom: var(--rule-ink);
	}

	@media (max-width: 900px) {
		.layout {
			grid-template-columns: 1fr;
		}
		.gallery {
			display: flex;
			overflow-x: auto;
			scroll-snap-type: x mandatory;
			margin-inline: calc(var(--gutter) * -1);
			gap: 4px;
		}
		.gallery figure,
		.gallery figure:first-child {
			flex: 0 0 88%;
			aspect-ratio: 4 / 5;
			scroll-snap-align: start;
		}
		.sticky {
			position: static;
		}
	}
</style>
