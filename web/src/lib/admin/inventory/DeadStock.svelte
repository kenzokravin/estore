<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { qs } from '../api';
	import { load } from '../mock';
	import { aud, date, num } from '../fmt';

	let { demo }: { demo: boolean } = $props();
	type D = { variant_id: string; sku: string; product_title: string; variant_label: string; stock: number; last_sale_at: string | null; avg_cost_aud: number; cash_tied_aud: number };
	let items = $state<D[]>([]);
	let totalCash = $state(0);
	let days = $state(90);
	let err = $state<string | null>(null);
	$effect(() => {
		load<{ items: D[]; total_cash_aud: number }>(`/inventory/dead-stock${qs({ days })}`, demo)
			.then((r) => ((items = r.items), (totalCash = r.total_cash_aud)))
			.catch((e) => (err = e.message));
	});
</script>

<div class="a-filters">
	<label class="field"><span>No Sales In (Days)</span><select bind:value={days}><option value={60}>60</option><option value={90}>90</option><option value={180}>180</option></select></label>
	<a class="btn a-btn" href="/admin/sales/new">Start A Clearance Sale</a>
</div>
{#if err}<p class="notice err">{err}</p>{/if}
<div class="kpis">
	<div><p class="label">Dead Variants<Info term="dead_stock" /></p><p class="k">{items.length}</p></div>
	<div><p class="label">Cash Tied Up<Info term="cash_tied" /></p><p class="k down">{aud(totalCash)}</p><p class="d">stock × average landed cost</p></div>
</div>
<div class="a-scroll">
	<table class="a-table">
		<thead><tr><th>Variant</th><th>SKU</th><th class="r">Stock</th><th>Last Sale</th><th class="r">Avg Cost<Info term="weighted_avg_cost" /></th><th class="r">Cash Tied<Info term="cash_tied" /></th></tr></thead>
		<tbody>
			{#each items as d (d.variant_id)}
				<tr><td>{d.product_title} — {d.variant_label}</td><td class="mono">{d.sku}</td><td class="r mono">{num(d.stock)}</td><td class="mono">{d.last_sale_at ? date(d.last_sale_at) : 'Never'}</td><td class="r mono">{aud(d.avg_cost_aud)}</td><td class="r mono">{aud(d.cash_tied_aud)}</td></tr>
			{:else}
				<tr><td colspan="6" class="a-empty">No dead stock.</td></tr>
			{/each}
		</tbody>
	</table>
</div>
