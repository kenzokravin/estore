<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { adm, qs } from '../api';
	import { load } from '../mock';
	import { aud, cents, dollars, num } from '../fmt';

	let { demo, writable }: { demo: boolean; writable: boolean } = $props();

	type Row = {
		variant_id: string;
		product_id: string;
		product_title: string;
		variant_label: string;
		sku: string;
		stock: number;
		threshold: number;
		avg_cost_aud: number;
		manual_cost_aud: number | null;
		value_aud: number;
		units_30d: number;
		days_cover: number | null;
		low: boolean;
	};
	let rows = $state<Row[]>([]);
	let totals = $state({ units: 0, value_aud: 0, low_count: 0 });
	let q = $state('');
	let lowOnly = $state(false);
	let err = $state<string | null>(null);
	let tick = $state(0);
	let adj = $state<{ row: Row; qty: number; reason: 'adjust' | 'damage' | 'count'; note: string } | null>(null);

	$effect(() => {
		void tick;
		load<{ items: Row[]; totals: typeof totals }>(`/inventory${qs({ q, low: lowOnly ? 'true' : undefined })}`, demo)
			.then((r) => {
				const t = q.toLowerCase();
				rows = r.items.filter((x) => (!lowOnly || x.low) && (!t || x.sku.toLowerCase().includes(t) || x.product_title.toLowerCase().includes(t)));
				totals = r.totals;
			})
			.catch((e) => (err = e.message));
	});

	async function saveRow(r: Row, patch: Partial<Pick<Row, 'threshold' | 'manual_cost_aud'>>) {
		try {
			await adm.put(`/inventory/${r.variant_id}`, patch);
			Object.assign(r, patch);
		} catch (x) {
			err = (x as Error).message;
		}
	}
	async function submitAdjust(e: SubmitEvent) {
		e.preventDefault();
		if (!adj) return;
		if (!adj.note.trim()) {
			err = 'A note is required for every stock adjustment.';
			return;
		}
		try {
			await adm.post('/inventory/adjust', { variant_id: adj.row.variant_id, qty: adj.qty, reason: adj.reason, note: adj.note });
			adj = null;
			tick++;
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

<div class="kpis">
	<div><p class="label">Units On Hand</p><p class="k">{num(totals.units)}</p></div>
	<div><p class="label">Stock Value (Landed)<Info term="stock_value" /></p><p class="k">{aud(totals.value_aud)}</p></div>
	<div><p class="label">Low Stock<Info term="low_stock" /></p><p class="k" class:down={totals.low_count > 0}>{totals.low_count}</p><p class="d">daily email to ops</p></div>
</div>
<div class="a-filters">
	<label class="field"><span>Search</span><input bind:value={q} placeholder="SKU or product" /></label>
	<label class="check"><input type="checkbox" bind:checked={lowOnly} /> Low stock only</label>
</div>
{#if err}<p class="notice err" role="alert">{err}</p>{/if}

{#if adj}
	<form class="a-card ed" onsubmit={submitAdjust}>
		<h2>Adjust {adj.row.sku}</h2>
		<p class="hint">Current stock {adj.row.stock}. Use + to add, − to remove. Every adjustment is logged with your name.</p>
		<div class="a-row">
			<label class="field"><span>Quantity (±)</span><input type="number" required bind:value={adj.qty} /></label>
			<label class="field">
				<span>Reason</span>
				<select bind:value={adj.reason}><option value="adjust">Adjustment</option><option value="damage">Damaged</option><option value="count">Stock Count</option></select>
			</label>
		</div>
		<label class="field"><span>Note (required)</span><input required bind:value={adj.note} placeholder="e.g. Stocktake 28 Nov — 2 missing" /></label>
		<p class="mono">New stock: {adj.row.stock + (adj.qty || 0)}</p>
		<div class="row"><button class="btn a-btn" disabled={!adj.qty}>Save Adjustment</button><button type="button" class="btn ghost a-btn" onclick={() => (adj = null)}>Cancel</button></div>
	</form>
{/if}

<div class="scroll">
	<table class="a-table">
		<thead><tr><th>Variant<Info term="variant" /></th><th>SKU<Info term="sku" /></th><th class="r">Stock</th><th class="r">Low At<Info term="low_stock" /></th><th class="r">Sold 30d</th><th class="r">Days Cover<Info term="days_cover" /></th><th class="r">Avg Landed<Info term="weighted_avg_cost" /></th><th class="r">Manual Cost<Info term="manual_cost" /></th><th class="r">Value<Info term="stock_value" /></th><th></th></tr></thead>
		<tbody>
			{#each rows as r (r.variant_id)}
				<tr>
					<td>{r.product_title}<br /><span class="label">{r.variant_label}</span></td>
					<td class="mono">{r.sku}</td>
					<td class="r mono">{num(r.stock)} {#if r.low}<span class="flag loss">Low</span>{/if}</td>
					<td class="r">
						{#if writable}<input class="cell num" type="number" min="0" value={r.threshold} onchange={(e) => saveRow(r, { threshold: Number(e.currentTarget.value) })} aria-label="Low-stock threshold for {r.sku}" />{:else}<span class="mono">{r.threshold}</span>{/if}
					</td>
					<td class="r mono">{num(r.units_30d)}</td>
					<td class="r mono">{r.days_cover == null ? '∞' : num(r.days_cover)}</td>
					<td class="r mono">{aud(r.avg_cost_aud)}</td>
					<td class="r">
						{#if writable}<input class="cell num" inputmode="decimal" placeholder="—" value={dollars(r.manual_cost_aud)} onchange={(e) => saveRow(r, { manual_cost_aud: cents(e.currentTarget.value) })} aria-label="Manual cost for {r.sku}" />{:else}<span class="mono">{aud(r.manual_cost_aud)}</span>{/if}
					</td>
					<td class="r mono">{aud(r.value_aud)}</td>
					<td class="r">{#if writable}<button class="btn ghost a-btn" onclick={() => (adj = { row: r, qty: 0, reason: 'adjust', note: '' })}>Adjust</button>{/if}</td>
				</tr>
			{:else}
				<tr><td colspan="10" class="a-empty">No stock rows.</td></tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.scroll {
		overflow-x: auto;
	}
	.num {
		max-width: 90px;
		text-align: right;
	}
	.ed {
		margin-bottom: 20px;
		max-width: 640px;
	}
	.hint {
		font-size: 13px;
		color: var(--grey-2);
		margin: 0;
	}
	.row {
		display: flex;
		gap: 8px;
	}
</style>
