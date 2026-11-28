<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { aud, pct } from '../fmt';
	import type { LossRow } from './types';

	let {
		rows,
		excluded = $bindable([]),
		readonly = false
	}: { rows: LossRow[]; excluded: string[]; readonly?: boolean } = $props();

	let flaggedOnly = $state(false);
	const shown = $derived(flaggedOnly ? rows.filter((r) => r.flag !== 'ok') : rows);
	const lossIds = $derived(rows.filter((r) => r.flag === 'loss').map((r) => r.variant_id));
	const allLossExcluded = $derived(lossIds.length > 0 && lossIds.every((id) => excluded.includes(id)));

	function toggle(id: string, on: boolean) {
		excluded = on ? excluded.filter((x) => x !== id) : [...new Set([...excluded, id])];
	}
	function excludeLoss() {
		excluded = [...new Set([...excluded, ...lossIds])];
	}
</script>

<div class="tools">
	<label class="check"><input type="checkbox" bind:checked={flaggedOnly} /> Show flagged only</label>
	{#if !readonly && lossIds.length}
		<button class="btn ghost a-btn" disabled={allLossExcluded} onclick={excludeLoss}>
			{allLossExcluded ? 'Loss Items Excluded' : `Exclude All Loss Items (${lossIds.length})`}
		</button>
	{/if}
</div>
<div class="scroll">
	<table class="a-table">
		<thead>
			<tr>
				{#if !readonly}<th><span class="visually-hidden">Include</span></th>{/if}
				<th>Variant</th><th>SKU</th><th class="r">Price</th><th class="r">Sale Price</th><th class="r">Landed Cost<Info term="landed_cost" /></th><th class="r">Est Fee<Info term="stripe_fee_est" /></th><th class="r">Est Ship<Info term="est_shipping" /></th><th class="r">Margin<Info term="loss_check" /></th><th class="r">Margin %</th><th class="r">Worst Case*<Info term="worst_case" /></th><th>Flag</th>
			</tr>
		</thead>
		<tbody>
			{#each shown as r (r.variant_id)}
				{@const ex = excluded.includes(r.variant_id)}
				<tr class={ex ? 'ex' : r.flag}>
					{#if !readonly}
						<td><input type="checkbox" aria-label="Include {r.sku}" checked={!ex} onchange={(e) => toggle(r.variant_id, e.currentTarget.checked)} /></td>
					{/if}
					<td>{r.product_title}<br /><span class="label">{r.variant_label}</span></td>
					<td class="mono">{r.sku}</td>
					<td class="r mono">{aud(r.price_aud)}</td>
					<td class="r mono">{aud(r.sale_price_aud)}</td>
					<td class="r mono">{aud(r.landed_cost_aud)}</td>
					<td class="r mono">{aud(r.fee_aud)}</td>
					<td class="r mono">{aud(r.ship_aud)}</td>
					<td class="r mono" class:neg={r.margin_aud < 0}>{aud(r.margin_aud)}</td>
					<td class="r mono">{pct(r.margin_pct)}</td>
					<td class="r mono" class:neg={r.worst_case_margin_aud < 0}>{aud(r.worst_case_margin_aud)}</td>
					<td>{#if ex}<span class="flag ok">Excluded</span>{:else}<span class="flag {r.flag}">{r.flag === 'ok' ? 'OK' : r.flag}</span>{/if}</td>
				</tr>
			{:else}
				<tr><td colspan="12" class="a-empty">{flaggedOnly ? 'No flagged variants.' : 'No variants in scope.'}</td></tr>
			{/each}
		</tbody>
	</table>
</div>
<p class="fn">Margin = sale price ex-GST − landed cost − est. Stripe fee − est. shipping. LOSS<Info term="loss_flag" /> &lt; $0, THIN<Info term="thin_flag" /> &lt; target margin<Info term="target_margin" />. *Worst case also applies the largest code that could still be used.</p>

<style>
	.tools {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 12px;
		margin-bottom: 10px;
	}
	.scroll {
		overflow-x: auto;
	}
	.neg {
		color: var(--danger);
		font-weight: 600;
	}
	tr.ex td {
		opacity: 0.45;
	}
	.fn {
		font-size: 12px;
		color: var(--grey-2);
		margin: 10px 0 0;
	}
</style>
