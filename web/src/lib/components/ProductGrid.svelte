<script lang="ts">
	import type { ProductSummary } from '$lib/types';
	import ProductCard from './ProductCard.svelte';
	let { products, cols = 4 }: { products: ProductSummary[]; cols?: 3 | 4 } = $props();
</script>

<ul class="grid c{cols}">
	{#each products as p, i (p.id)}
		<li><ProductCard product={p} eager={i < 2} /></li>
	{/each}
</ul>

<style>
	.grid {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 40px 16px;
		grid-template-columns: repeat(2, minmax(0, 1fr));
	}
	@media (min-width: 1024px) {
		.c4 {
			grid-template-columns: repeat(4, minmax(0, 1fr));
		}
		.c3 {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
	}
	@media (max-width: 420px) {
		.grid {
			gap: 32px 10px;
		}
	}
</style>
