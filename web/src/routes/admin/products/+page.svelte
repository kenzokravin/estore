<script lang="ts">
	import { date } from '$lib/admin/fmt';
	import { goto } from '$app/navigation';
	import { load } from '$lib/admin/mock';
	import { qs } from '$lib/admin/api';
	import type { Money } from '$lib/types';

	let { data } = $props();

	type Row = { id: string; slug: string; title: string; status: string; price: Money; stock: number; variants: number; featured: boolean; updated_at: string };
	let rows = $state<Row[]>([]);
	let total = $state(0);
	let q = $state('');
	let status = $state('');
	let err = $state<string | null>(null);

	$effect(() => {
		load<{ items: Row[]; total: number }>(`/products${qs({ q, status })}`, data.demo)
			.then((r) => ((rows = r.items), (total = r.total)))
			.catch((e) => (err = e.message));
	});
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Catalogue · {total}</p><h1>Products</h1></div>
		<div class="actions"><a class="btn a-btn" href="/admin/products/new">New Product</a></div>
	</header>
	<div class="a-filters">
		<label class="field"><span>Search</span><input bind:value={q} placeholder="Title or SKU" /></label>
		<label class="field">
			<span>Status</span>
			<select bind:value={status}><option value="">All</option><option value="active">Active</option><option value="draft">Draft</option><option value="archived">Archived</option></select>
		</label>
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}
	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>Title</th><th>Status</th><th class="r">Price (AUD)</th><th class="r">Variants</th><th class="r">Stock</th><th>Updated</th></tr></thead>
			<tbody>
				{#each rows as r (r.id)}
					<tr class="click" onclick={() => goto(`/admin/products/${r.id}`)}>
						<td><a href="/admin/products/{r.id}">{r.title}</a>{#if r.featured}&nbsp;<span class="pill">Featured</span>{/if}</td>
						<td><span class="pill {r.status}">{r.status}</span></td>
						<td class="r mono">{r.price.formatted}</td>
						<td class="r mono">{r.variants}</td>
						<td class="r mono" class:low={r.stock < 10}>{r.stock}</td>
						<td class="mono">{date(r.updated_at)}</td>
					</tr>
				{:else}
					<tr><td colspan="6" class="a-empty">No products yet. <a href="/admin/products/new">Add your first</a>.</td></tr>
				{/each}
			</tbody>
		</table>
	</div>
</div>

<style>
	.low {
		color: var(--danger);
	}
</style>
