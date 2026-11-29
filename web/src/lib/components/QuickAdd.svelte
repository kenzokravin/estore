<script lang="ts">
	import type { Product } from '$lib/types';
	import { cart } from '$lib/cart.svelte';
	import Modal from './Modal.svelte';
	import Price from './Price.svelte';
	import OptionPicker from './OptionPicker.svelte';
	import { fade } from 'svelte/transition';
	import { isColourOption } from '$lib/colours';

	// Size/colour sheet for Quick Add. Opened by ProductGrid only when a product has a real choice to make.
	let { product = $bindable(null), reveal = true }: { product: Product | null; /** open the cart drawer after adding */ reveal?: boolean } = $props();

	let open = $state(false);
	let selected = $state<Record<string, string>>({});
	let adding = $state(false);
	let err = $state<string | null>(null);

	$effect.pre(() => {
		if (!product) return;
		const init: Record<string, string> = {};
		for (const o of product.options) if (o.values.length === 1) init[o.name] = o.values[0];
		selected = init;
		err = null;
		open = true;
	});
	$effect(() => {
		if (!open) product = null;
	});

	const complete = $derived(!!product && product.options.every((o) => selected[o.name]));
	const variant = $derived(
		product && complete ? (product.variants.find((v) => product!.options.every((o) => v.options[o.name] === selected[o.name])) ?? null) : null
	);
	const shown = $derived(variant ?? product?.variants[0] ?? null);
	// Photo follows the picked colour when an image is tagged with it (PLAN 71), else the main photo.
	const photo = $derived.by(() => {
		if (!product) return null;
		const opt = product.options.find((o) => isColourOption(o.name));
		const col = opt ? selected[opt.name] : undefined;
		return (col && product.images.find((i) => i.colour === col)) || product.image || product.images[0] || null;
	});

	async function add() {
		if (!variant) return;
		adding = true;
		err = null;
		try {
			await cart.add(variant.id, 1, reveal);
			open = false;
		} catch {
			err = cart.error ?? 'Could not add to cart.';
		} finally {
			adding = false;
		}
	}
</script>

<Modal bind:open label="Quick Add">
	{#if product}
		<div class="qa">
			<div class="media">
				{#if photo}
					{#key photo.url}
						<img in:fade={{ duration: 180 }} src={photo.url} srcset={photo.srcset ?? undefined} sizes="(min-width: 560px) 270px, 40vw" alt={photo.alt} width={photo.width} height={photo.height} />
					{/key}
				{/if}
			</div>
			<div class="info">
				<h3>{product.title}</h3>
				{#if shown}<Price price={shown.price} compare={shown.compare_at} />{/if}
			</div>
			<div class="opts">
				<OptionPicker options={product.options} variants={product.variants} bind:selected />
				<button class="btn block" onclick={add} disabled={!variant || !variant.in_stock || adding}>
					{#if !complete}Select {product.options.find((o) => !selected[o.name])?.name}
					{:else if variant && !variant.in_stock}Sold Out
					{:else if adding}Adding…
					{:else}Add To Cart{/if}
				</button>
				{#if err}<p class="notice err" role="alert">{err}</p>{/if}
				<a class="more label" href="/products/{product.slug}">View Full Details</a>
			</div>
		</div>
	{/if}
</Modal>

<style>
	/* Desktop: large photo left (4:5), title/price + options right. Phone: photo + title side by side, options below. */
	.qa {
		display: grid;
		grid-template-columns: minmax(0, 270px) minmax(0, 1fr);
		grid-template-areas:
			'media info'
			'media opts';
		grid-template-rows: auto 1fr;
		column-gap: 24px;
		row-gap: 18px;
		align-items: start;
	}
	.media {
		grid-area: media;
		position: relative;
		aspect-ratio: 4 / 5;
		background: var(--grey-1);
		overflow: hidden;
	}
	.media img {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.info {
		grid-area: info;
	}
	.opts {
		grid-area: opts;
		display: grid;
		gap: 20px;
		min-width: 0;
	}
	h3 {
		font-size: 20px;
		margin-bottom: 8px;
	}
	.more {
		justify-self: center;
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	@media (max-width: 559px) {
		.qa {
			grid-template-columns: 40% minmax(0, 1fr);
			grid-template-areas:
				'media info'
				'opts opts';
			grid-template-rows: auto auto;
			column-gap: 16px;
			row-gap: 20px;
			align-items: center;
		}
		h3 {
			font-size: 17px;
		}
	}
</style>
