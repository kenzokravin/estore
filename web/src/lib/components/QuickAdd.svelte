<script lang="ts">
	import type { Product } from '$lib/types';
	import { cart } from '$lib/cart.svelte';
	import Modal from './Modal.svelte';
	import Price from './Price.svelte';
	import OptionPicker from './OptionPicker.svelte';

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
			<div class="head">
				{#if product.image}
					<img src={product.image.url} alt={product.image.alt} width={product.image.width} height={product.image.height} />
				{/if}
				<div>
					<h3>{product.title}</h3>
					{#if shown}<Price price={shown.price} compare={shown.compare_at} />{/if}
				</div>
			</div>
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
	{/if}
</Modal>

<style>
	.qa {
		display: grid;
		gap: 20px;
	}
	.head {
		display: grid;
		grid-template-columns: 80px minmax(0, 1fr);
		gap: 14px;
		align-items: center;
	}
	.head img {
		width: 80px;
		height: 100px;
		object-fit: cover;
		background: var(--grey-1);
	}
	h3 {
		font-size: 16px;
		margin-bottom: 6px;
	}
	.more {
		justify-self: center;
		text-decoration: underline;
		text-underline-offset: 3px;
	}
</style>
