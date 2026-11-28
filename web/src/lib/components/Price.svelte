<script lang="ts">
	import type { Money } from '$lib/types';
	let { price, compare = null, size = 'md' }: { price: Money; compare?: Money | null; size?: 'sm' | 'md' | 'lg' } = $props();
	const onSale = $derived(!!compare && compare.amount > price.amount);
</script>

<span class="price {size}" class:sale={onSale}>
	<span class="now">{price.formatted}</span>
	{#if onSale && compare}<s class="was" aria-label="Was {compare.formatted}">{compare.formatted}</s>{/if}
	<span class="cur">{price.currency}</span>
</span>

<style>
	.price {
		font-family: var(--font-mono);
		display: inline-flex;
		align-items: baseline;
		gap: 8px;
		font-size: 13px;
		letter-spacing: 0.02em;
	}
	.lg {
		font-size: 18px;
	}
	.sm {
		font-size: 12px;
	}
	.sale .now {
		color: var(--accent);
	}
	.was {
		color: var(--grey-2);
	}
	.cur {
		color: var(--grey-2);
		font-size: 0.8em;
	}
</style>
