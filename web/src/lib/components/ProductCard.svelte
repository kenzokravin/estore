<script lang="ts">
	import type { ProductSummary } from '$lib/types';
	import Price from './Price.svelte';
	import Star from './Star.svelte';

	let { product, eager = false }: { product: ProductSummary; eager?: boolean } = $props();
	const sale = $derived(product.badges.includes('sale') || (!!product.compare_at && product.compare_at.amount > product.price.amount));
	const isNew = $derived(product.badges.includes('new'));
</script>

<a class="card" href="/products/{product.slug}">
	<div class="media" class:swap={!!product.hover_image}>
		{#if product.image}
			<img
				src={product.image.url}
				srcset={product.image.srcset ?? undefined}
				sizes="(min-width: 1024px) 25vw, (min-width: 640px) 50vw, 100vw"
				alt={product.image.alt}
				width={product.image.width}
				height={product.image.height}
				loading={eager ? 'eager' : 'lazy'}
				decoding="async"
			/>
		{/if}
		{#if product.hover_image}
			<img
				class="hover"
				src={product.hover_image.url}
				alt=""
				aria-hidden="true"
				width={product.hover_image.width}
				height={product.hover_image.height}
				loading="lazy"
				decoding="async"
			/>
		{/if}
		<div class="tags">
			{#if sale}<span class="tag sale">Sale</span>{/if}
			{#if isNew}<span class="tag">New</span>{/if}
		</div>
		{#if product.featured}<span class="feat" title="Southstar Pick"><Star label="Southstar Pick" /></span>{/if}
	</div>
	<div class="meta">
		<div>
			<h3>{product.title}</h3>
			{#if product.subtitle}<p class="label">{product.subtitle}</p>{/if}
		</div>
		<Price price={product.price} compare={product.compare_at} size="sm" />
	</div>
</a>

<style>
	.card {
		display: block;
	}
	.media {
		position: relative;
		aspect-ratio: 4 / 5;
		overflow: hidden;
		background: var(--grey-1);
	}
	.media img {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		transition:
			opacity var(--dur) var(--ease),
			transform var(--dur-slow) var(--ease);
	}
	.hover {
		opacity: 0;
	}
	@media (hover: hover) {
		.card:hover .swap img:first-child {
			opacity: 0;
		}
		.card:hover .hover {
			opacity: 1;
		}
		.card:hover .media img {
			transform: scale(1.02);
		}
	}
	.tags {
		position: absolute;
		top: 12px;
		left: 12px;
		display: flex;
		gap: 6px;
	}
	.tag {
		font-family: var(--font-mono);
		font-size: 10px;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		padding: 4px 8px;
		background: var(--white);
		color: var(--ink);
	}
	.tag.sale {
		background: var(--accent);
		color: var(--white);
	}
	.feat {
		position: absolute;
		top: 12px;
		right: 12px;
		color: var(--accent);
		font-size: 16px;
		line-height: 1;
	}
	.meta {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 12px;
		padding-top: 14px;
	}
	h3 {
		font-size: 14px;
		letter-spacing: 0;
		margin-bottom: 4px;
	}
	.label {
		margin: 0;
	}
</style>
