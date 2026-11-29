<script lang="ts">
	import type { Money } from '$lib/types';
	let {
		price,
		compare = null,
		size = 'md',
		off = true
	}: { price: Money; compare?: Money | null; size?: 'sm' | 'md' | 'lg'; /** show the −N% tag */ off?: boolean } = $props();
	const onSale = $derived(!!compare && compare.amount > price.amount);
	// Whole-percent saving, floored so we never overstate it ("−20%" on a 19.6% cut would mislead).
	const pct = $derived(onSale && compare ? Math.floor(((compare.amount - price.amount) / compare.amount) * 100) : 0);
</script>

<span class="price {size}" class:sale={onSale}>
	<span class="now">{price.formatted}</span>
	{#if onSale && compare}<s class="was" aria-label="Was {compare.formatted}">{compare.formatted}</s>{/if}
	{#if off && pct >= 1}<span class="off" aria-label="{pct}% off">−{pct}%</span>{/if}
</span>

<style>
	.price {
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		display: inline-flex;
		align-items: baseline;
		gap: 8px;
		font-size: 15px;
		font-weight: 500;
		letter-spacing: 0.02em;
		flex-wrap: wrap;
		row-gap: 2px;
	}
	.lg {
		font-size: 22px;
	}
	.sm {
		font-size: 14px;
	}
	.sale .now {
		color: var(--accent);
	}
	.was {
		color: var(--grey-2);
	}
	.was {
		font-weight: 400;
	}
	.off {
		align-self: center;
		padding: 2px 6px;
		background: var(--accent);
		color: var(--white);
		font-size: max(10px, 0.7em);
		font-weight: 600;
		letter-spacing: 0.06em;
		line-height: 1.3;
	}
</style>
