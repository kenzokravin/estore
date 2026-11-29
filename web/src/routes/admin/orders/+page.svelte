<script lang="ts">
	import { dt } from '$lib/admin/fmt';
	import Info from '$lib/admin/Info.svelte';
	import { goto } from '$app/navigation';
	import { load } from '$lib/admin/mock';
	import { qs } from '$lib/admin/api';
	import type { Money } from '$lib/types';

	let { data } = $props();
	type Row = { id: string; number: string; placed_at: string; email: string; status: string; total: Money; channel: string; radar_risk_level: 'normal' | 'elevated' | 'highest' | null };
	let rows = $state<Row[]>([]);
	let total = $state(0);
	let status = $state('');
	let q = $state('');
	let pg = $state(1);
	let err = $state<string | null>(null);

	$effect(() => {
		load<{ items: Row[]; total: number }>(`/orders${qs({ status, q, page: pg })}`, data.demo)
			.then((r) => ((rows = r.items), (total = r.total)))
			.catch((e) => (err = e.message));
	});
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Sales · {total}</p><h1>Orders</h1></div>
		<div class="actions"><a class="btn ghost a-btn" href="/api/admin/orders.csv{qs({ status })}">Export CSV</a></div>
	</header>
	<div class="a-filters">
		<label class="field"><span>Search</span><input bind:value={q} placeholder="Order # or email" /></label>
		<label class="field">
			<span>Status</span>
			<select bind:value={status}>
				<option value="">All</option><option value="paid">To Ship</option><option value="shipped">Shipped</option><option value="refunded">Refunded</option><option value="return_requested">Return Requested</option>
			</select>
		</label>
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}
	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>Order</th><th>Date</th><th>Customer</th><th>Channel<Info term="channel" /></th><th>Status</th><th>Risk<Info term="radar" /></th><th class="r">Total</th></tr></thead>
			<tbody>
				{#each rows as r (r.id)}
					<tr class="click" onclick={() => goto(`/admin/orders/${r.id}`)}>
						<td class="mono"><a href="/admin/orders/{r.id}">#{r.number}</a></td>
						<td class="mono">{dt(r.placed_at)}</td>
						<td>{r.email}</td>
						<td>{r.channel}</td>
						<td><span class="pill {r.status}">{r.status}</span></td>
						<td>{#if r.radar_risk_level && r.radar_risk_level !== 'normal'}<span class="risk {r.radar_risk_level}">{r.radar_risk_level}</span>{:else}<span class="label">—</span>{/if}</td>
						<td class="r mono">{r.total.formatted}</td>
					</tr>
				{:else}
					<tr><td colspan="7" class="a-empty">No orders.</td></tr>
				{/each}
			</tbody>
		</table>
	</div>
	<div class="a-pager">
		<button class="btn ghost a-btn" disabled={pg <= 1} onclick={() => pg--}>Prev</button>
		<span>Page {pg}</span>
		<button class="btn ghost a-btn" disabled={rows.length < 20} onclick={() => pg++}>Next</button>
	</div>
</div>
