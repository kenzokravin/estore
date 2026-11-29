<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { qs } from '../api';
	import { load } from '../mock';
	import { aud, dt } from '../fmt';

	let { demo }: { demo: boolean } = $props();
	type M = { id: string; at: string; sku: string; product_title: string; variant_label: string; qty: number; reason: string; ref_type: string | null; ref_id: string | null; unit_cost_aud: number | null; actor: string; note: string | null };
	let items = $state<M[]>([]);
	let total = $state(0);
	let reason = $state('');
	let pg = $state(1);
	let err = $state<string | null>(null);
	$effect(() => {
		load<{ items: M[]; total: number }>(`/inventory/movements${qs({ reason, page: pg })}`, demo)
			.then((r) => ((items = reason ? r.items.filter((m) => m.reason === reason) : r.items), (total = r.total)))
			.catch((e) => (err = e.message));
	});
	const ref = (m: M) => (m.ref_type === 'order' ? `/admin/orders/${m.ref_id}` : m.ref_type === 'po' ? `/admin/inventory/po/${m.ref_id}` : null);
</script>

<div class="a-filters">
	<label class="field">
		<span>Reason</span>
		<select bind:value={reason}>
			<option value="">All</option>
			{#each ['sale', 'return', 'po_receive', 'adjust', 'damage', 'count'] as r (r)}<option value={r}>{r.replace('_', ' ')}</option>{/each}
		</select>
	</label>
</div>
{#if err}<p class="notice err">{err}</p>{/if}
<div class="a-scroll">
	<table class="a-table">
		<thead><tr><th>When</th><th>Variant</th><th class="r">Qty</th><th>Reason<Info term="movement" /></th><th>Ref</th><th class="r">Unit Cost<Info term="landed_cost" /></th><th>By</th></tr></thead>
		<tbody>
			{#each items as m (m.id)}
				<tr>
					<td class="mono">{dt(m.at)}</td>
					<td>{m.product_title} — {m.variant_label}<br /><span class="mono label">{m.sku}</span></td>
					<td class="r mono" class:down={m.qty < 0} class:up={m.qty > 0}>{m.qty > 0 ? '+' : ''}{m.qty}</td>
					<td><span class="pill">{m.reason.replace('_', ' ')}</span>{#if m.note}<br /><span class="label">{m.note}</span>{/if}</td>
					<td class="mono">{#if ref(m)}<a href={ref(m)}>{m.ref_id}</a>{:else}—{/if}</td>
					<td class="r mono">{aud(m.unit_cost_aud)}</td>
					<td>{m.actor}</td>
				</tr>
			{/each}
		</tbody>
	</table>
</div>
<div class="a-pager">
	<button class="btn ghost a-btn" disabled={pg <= 1} onclick={() => pg--}>Prev</button>
	<span>Page {pg} · {total} movements</span>
	<button class="btn ghost a-btn" disabled={items.length < 14} onclick={() => pg++}>Next</button>
</div>
