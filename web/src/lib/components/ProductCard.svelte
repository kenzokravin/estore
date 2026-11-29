<script lang="ts">
	import type { ProductSummary } from '$lib/types';
	import { GENDER_LABEL } from '$lib/filters';
	import Price from './Price.svelte';
	import Icon from './Icon.svelte';

	let {
		product,
		eager = false,
		onquick,
		quickBusy = false
	}: { product: ProductSummary; eager?: boolean; onquick?: (p: ProductSummary) => void; quickBusy?: boolean } = $props();
	const sale = $derived(product.badges.includes('sale') || (!!product.compare_at && product.compare_at.amount > product.price.amount));
	const isNew = $derived(product.badges.includes('new'));
	// Same floored % as Price; the tag falls back to "Sale" when there's no compare-at price to compute it from.
	const pct = $derived(
		product.compare_at && product.compare_at.amount > product.price.amount
			? Math.floor(((product.compare_at.amount - product.price.amount) / product.compare_at.amount) * 100)
			: 0
	);
</script>

<div class="card">
<a class="link" href="/products/{product.slug}">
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
			{#if sale}<span class="tag sale">{#if pct >= 1}<span aria-label="{pct}% off">−{pct}%</span>{:else}Sale{/if}</span>{/if}
			{#if isNew}<span class="tag">New</span>{/if}
		</div>
	</div>
	<div class="meta">
		<div>
			{#if product.gender && GENDER_LABEL[product.gender]}<p class="gender">{GENDER_LABEL[product.gender]}</p>{/if}
			<h3>{product.title}</h3>
			{#if product.subtitle}<p class="label">{product.subtitle}</p>{/if}
		</div>
		<Price price={product.price} compare={product.compare_at} size="sm" off={false} />
	</div>
</a>
{#if onquick}
	<!-- Sibling of the link (a button can't nest in <a>); sits over the image's bottom-right corner. -->
	<button class="quick" type="button" aria-label="Quick Add {product.title}" aria-busy={quickBusy} disabled={quickBusy} onclick={() => onquick(product)}>
		<Icon name="bag-plus" size={18} />
	</button>
{/if}
</div>

<style>
	.card {
		position: relative;
		container-type: inline-size; /* lets .quick size off the card width (cqw) */
	}
	.link {
		display: block;
	}
	.quick {
		position: absolute;
		/* bottom-right of the 4:5 image: card width × 1.25 is the image height */
		top: calc(100cqw * 1.25 - 52px);
		right: 10px;
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: var(--white);
		color: var(--ink);
		box-shadow: 0 1px 4px rgb(10 10 10 / 0.15);
		cursor: pointer;
		transition:
			opacity var(--dur-fast) var(--ease),
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	.quick:hover {
		background: var(--ink);
		color: var(--white);
	}
	.quick:disabled {
		cursor: progress;
		opacity: 0.6;
	}
	.quick:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	/* Mouse: reveal on hover/focus. Touch: always visible. */
	@media (hover: hover) {
		.quick {
			opacity: 0;
		}
		.card:hover .quick,
		.card:focus-within .quick,
		.quick:disabled {
			opacity: 1;
		}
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
		transition: opacity var(--dur) var(--ease);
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
	}
	.tags {
		position: absolute;
		top: 12px;
		left: 12px;
		display: flex;
		gap: 6px;
	}
	.tag {
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 10px;
		font-weight: 700;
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
	.meta {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 12px;
		padding-top: 14px;
	}
	/* Gender line: catalog view only (shown by ProductGrid's .tight), like Vibram's "MEN"/"WOMEN". */
	.gender {
		display: none;
		margin: 0 0 8px;
		font-size: 11px;
		font-weight: 700;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--ink);
	}
	h3 {
		font-size: 14px;
		letter-spacing: 0;
		margin-bottom: 4px;
	}
	.label {
		margin: 0;
	}
	@media (max-width: 600px) {
		.meta {
			flex-direction: column;
			gap: 6px;
			padding-top: 12px;
		}
	}
</style>
