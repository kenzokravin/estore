<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { goto } from '$app/navigation';
	import { load } from '$lib/admin/mock';
	import { qs } from '$lib/admin/api';
	import { aud, num } from '$lib/admin/fmt';

	let { data } = $props();
	type O = { id: string; name: string; abn: string; status: string; type: string; members: number; orders: number; revenue_aud: number; terms: string };
	let rows = $state<O[]>([]);
	let status = $state('');
	let err = $state<string | null>(null);
	$effect(() => {
		load<{ items: O[] }>(`/orgs${qs({ status })}`, data.demo)
			.then((r) => (rows = status ? r.items.filter((o) => o.status === status) : r.items))
			.catch((e) => (err = e.message));
	});
	const TERMS: Record<string, string> = { card: 'Card', net14: 'Net 14', net30: 'Net 30' };
</script>

<div class="a-page">
	<header class="a-head"><div><p class="label">Partners</p><h1>Commercial Operators<Info term="operator" /></h1></div></header>
	<div class="chips">
		{#each [['', 'All'], ['pending', 'Pending'], ['approved', 'Approved'], ['rejected', 'Rejected']] as [v, l] (v)}<button class:on={status === v} onclick={() => (status = v)}>{l}</button>{/each}
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}
	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>Business</th><th>ABN<Info term="abn" /></th><th>Type</th><th>Status</th><th>Terms<Info term="invoice_terms" /></th><th class="r">Members</th><th class="r">Orders</th><th class="r">Revenue</th></tr></thead>
			<tbody>
				{#each rows as o (o.id)}
					<tr class="click" onclick={() => goto(`/admin/operators/${o.id}`)}>
						<td><a href="/admin/operators/{o.id}">{o.name}</a></td>
						<td class="mono">{o.abn}</td>
						<td>{o.type}</td>
						<td><span class="pill" class:on={o.status === 'approved'} class:draft={o.status === 'pending'}>{o.status}</span></td>
						<td>{TERMS[o.terms] ?? o.terms}</td>
						<td class="r mono">{o.members}</td>
						<td class="r mono">{num(o.orders)}</td>
						<td class="r mono">{aud(o.revenue_aud)}</td>
					</tr>
				{:else}
					<tr><td colspan="8" class="a-empty">No operators.</td></tr>
				{/each}
			</tbody>
		</table>
	</div>
</div>
