<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { goto } from '$app/navigation';
	import { load } from '$lib/admin/mock';
	import { qs } from '$lib/admin/api';
	import { aud, dt, sydZone } from '$lib/admin/fmt';
	import { canWrite } from '$lib/admin/roles';

	let { data } = $props();

	type Row = {
		id: string;
		name: string;
		status: 'draft' | 'scheduled' | 'live' | 'ended';
		type: 'percent' | 'fixed' | 'set_price';
		value: number;
		starts_at: string | null;
		ends_at: string | null;
		block_codes: boolean;
		targets_summary: string;
		variants: number;
	};
	let rows = $state<Row[]>([]);
	let all = $state<Row[]>([]);
	let status = $state('');
	let err = $state<string | null>(null);

	$effect(() => {
		load<{ items: Row[] }>(`/sales${qs({ status })}`, data.demo)
			.then((r) => (rows = r.items))
			.catch((e) => (err = e.message));
	});
	$effect(() => {
		load<{ items: Row[] }>('/sales', data.demo)
			.then((r) => (all = r.items))
			.catch(() => {});
	});

	const count = (s: string) => all.filter((r) => !s || r.status === s).length;
	const off = (r: Row) => (r.type === 'percent' ? `${r.value}% off` : r.type === 'fixed' ? `${aud(r.value)} off` : `Set to ${aud(r.value)}`);
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Promotions</p><h1>Sales</h1></div>
		{#if canWrite(data.me?.role, 'sales')}<div class="actions"><a class="btn a-btn" href="/admin/sales/new">New Sale</a></div>{/if}
	</header>
	<p class="notice">Sales reduce prices automatically — no code needed. Lowest price wins and sales never stack. Times shown in Sydney time ({sydZone(null)}).</p>
	<div class="chips" style="margin-top:16px">
		{#each [['', 'All'], ['live', 'Live'], ['scheduled', 'Scheduled'], ['draft', 'Draft'], ['ended', 'Ended']] as [v, l] (v)}
			<button class:on={status === v} onclick={() => (status = v)}>{l}<span class="n">{count(v)}</span></button>
		{/each}
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}
	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>Name</th><th>Status</th><th>Discount</th><th>Applies To</th><th class="r">Variants</th><th>Starts</th><th>Ends</th><th>Codes<Info term="block_codes" /></th></tr></thead>
			<tbody>
				{#each rows as r (r.id)}
					<tr class="click" onclick={() => goto(`/admin/sales/${r.id}`)}>
						<td><a href="/admin/sales/{r.id}">{r.name}</a></td>
						<td><span class="pill {r.status}">{r.status}</span></td>
						<td class="mono">{off(r)}</td>
						<td>{r.targets_summary}</td>
						<td class="r mono">{r.variants}</td>
						<td class="mono">{dt(r.starts_at)}</td>
						<td class="mono">{dt(r.ends_at)}</td>
						<td>{r.block_codes ? 'Blocked' : 'Allowed'}</td>
					</tr>
				{:else}
					<tr><td colspan="8" class="a-empty">No sales.</td></tr>
				{/each}
			</tbody>
		</table>
	</div>
</div>
