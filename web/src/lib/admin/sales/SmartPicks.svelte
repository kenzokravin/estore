<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { load } from '../mock';
	import { qs } from '../api';
	import { aud, num, pct } from '../fmt';
	import Tabs from '../Tabs.svelte';
	import type { SmartPick, Target } from './types';

	let { demo, targets = $bindable() }: { demo: boolean; targets: Target[] } = $props();

	let kind = $state('low_performers');
	let n = $state(5);
	let days = $state(180);
	let items = $state<SmartPick[]>([]);
	let err = $state<string | null>(null);

	$effect(() => {
		load<{ items: SmartPick[] }>(`/sales/smart-picks${qs({ kind, n, days })}`, demo)
			.then((r) => ((items = r.items), (err = null)))
			.catch((e) => (err = e.message));
	});

	const picked = (id: string) => targets.some((t) => t.type === 'variant' && t.id === id);
	function toggle(r: SmartPick, on: boolean) {
		targets = on
			? [...targets.filter((t) => t.type !== 'all'), { type: 'variant', id: r.variant_id, label: `${r.product_title} — ${r.variant_label}` }]
			: targets.filter((t) => !(t.type === 'variant' && t.id === r.variant_id));
	}
	function tickAll() {
		for (const r of items) if (!picked(r.variant_id)) toggle(r, true);
	}
</script>

<Tabs
	tabs={[
		{ id: 'low_performers', label: 'Low Performers' },
		{ id: 'dead_stock', label: 'Dead Stock' },
		{ id: 'overstock', label: 'Overstock' },
		{ id: 'bottom_contribution', label: 'Bottom N Contribution' }
	]}
	bind:value={kind}
/>
<div class="row">
	<p class="hint">
		{#if kind === 'low_performers'}Worst 90-day sell-through.<Info term="sell_through" />
		{:else if kind === 'dead_stock'}No sales in 90 days — cash tied up at average landed cost.<Info term="dead_stock" />
		{:else if kind === 'overstock'}More than the chosen days of stock cover at the 90-day sales rate.<Info term="overstock" />
		{:else}Lowest total contribution margin over 90 days.{/if}
	</p>
	{#if kind === 'overstock'}<label class="field inl"><span>Days Cover &gt;<Info term="days_cover" /></span><input type="number" min="30" step="30" bind:value={days} /></label>{/if}
	{#if kind === 'low_performers' || kind === 'bottom_contribution'}<label class="field inl"><span>N</span><input type="number" min="1" max="50" bind:value={n} /></label>{/if}
	<button class="btn ghost a-btn" onclick={tickAll} disabled={!items.length}>Tick All</button>
</div>
{#if err}<p class="notice err">{err}</p>{/if}
<div class="scroll">
	<table class="a-table">
		<thead><tr><th></th><th>Variant</th><th>SKU</th><th class="r">Stock</th><th class="r">Units 90d</th><th class="r">Sell-Through<Info term="sell_through" /></th><th class="r">Days Cover<Info term="days_cover" /></th><th class="r">Contribution<Info term="contribution" /></th><th class="r">Cash Tied<Info term="cash_tied" /></th></tr></thead>
		<tbody>
			{#each items as r (r.variant_id)}
				<tr>
					<td><input type="checkbox" aria-label="Add {r.sku}" checked={picked(r.variant_id)} onchange={(e) => toggle(r, e.currentTarget.checked)} /></td>
					<td>{r.product_title}<br /><span class="label">{r.variant_label}</span></td>
					<td class="mono">{r.sku}</td>
					<td class="r mono">{num(r.stock)}</td>
					<td class="r mono">{num(r.units_90d)}</td>
					<td class="r mono">{pct(r.sell_through_pct, 0)}</td>
					<td class="r mono">{r.days_cover == null ? '∞' : num(r.days_cover)}</td>
					<td class="r mono">{aud(r.contribution_aud)}</td>
					<td class="r mono">{aud(r.cash_tied_aud)}</td>
				</tr>
			{:else}
				<tr><td colspan="9" class="a-empty">Nothing matches.</td></tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.row {
		display: flex;
		gap: 12px;
		align-items: end;
		margin-bottom: 10px;
	}
	.hint {
		flex: 1;
		font-size: 13px;
		color: var(--grey-2);
		margin: 0;
	}
	.inl input {
		height: 34px;
		width: 90px;
	}
	.scroll {
		overflow-x: auto;
	}
</style>
