<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { load } from '$lib/admin/mock';
	import { date } from '$lib/admin/fmt';
	import { formatMoney } from '$lib/currency';
	import { canWrite } from '$lib/admin/roles';
	import Tabs from '$lib/admin/Tabs.svelte';
	import Stock from '$lib/admin/inventory/Stock.svelte';
	import Movements from '$lib/admin/inventory/Movements.svelte';
	import DeadStock from '$lib/admin/inventory/DeadStock.svelte';
	import Suppliers from '$lib/admin/inventory/Suppliers.svelte';

	let { data } = $props();
	const writable = $derived(canWrite(data.me?.role, 'inventory'));
	const poWritable = $derived(canWrite(data.me?.role, 'inventory'));

	let tab = $state(page.url.searchParams.get('tab') ?? 'stock');
	type PO = { id: string; number: string; supplier_name: string; status: string; currency: string; total: number; ordered_at: string | null; expected_at: string | null };
	let pos = $state<PO[]>([]);
	$effect(() => {
		if (tab !== 'po') return;
		load<{ items: PO[] }>('/purchase-orders', data.demo).then((r) => (pos = r.items)).catch(() => {});
	});
</script>

<div class="a-page wide">
	<header class="a-head">
		<div><p class="label">Catalogue{writable ? '' : ' · Read Only'}</p><h1>Inventory</h1></div>
		{#if tab === 'po' && poWritable}<div class="actions"><a class="btn a-btn" href="/admin/inventory/po/new">New Purchase Order</a></div>{/if}
	</header>
	<Tabs
		tabs={[
			{ id: 'stock', label: 'Stock Levels' },
			{ id: 'movements', label: 'Movements' },
			{ id: 'dead', label: 'Dead Stock' },
			{ id: 'po', label: 'Purchase Orders' },
			{ id: 'suppliers', label: 'Suppliers' }
		]}
		bind:value={tab}
	/>
	{#if tab === 'stock'}<Stock demo={data.demo} {writable} />
	{:else if tab === 'movements'}<Movements demo={data.demo} />
	{:else if tab === 'dead'}<DeadStock demo={data.demo} />
	{:else if tab === 'suppliers'}<Suppliers demo={data.demo} writable={poWritable} />
	{:else if tab === 'po'}
		<div class="a-scroll">
			<table class="a-table">
				<thead><tr><th>PO<Info term="po" /></th><th>Supplier</th><th>Status</th><th>Ordered</th><th>Expected</th><th class="r">Total</th></tr></thead>
				<tbody>
					{#each pos as p (p.id)}
						<tr class="click" onclick={() => goto(`/admin/inventory/po/${p.id}`)}>
							<td class="mono"><a href="/admin/inventory/po/{p.id}">{p.number}</a></td>
							<td>{p.supplier_name}</td>
							<td><span class="pill {p.status === 'received' ? 'on' : p.status === 'draft' ? 'draft' : ''}">{p.status}</span></td>
							<td class="mono">{date(p.ordered_at)}</td>
							<td class="mono">{date(p.expected_at)}</td>
							<td class="r mono">{formatMoney(p.total, p.currency)} {p.currency}</td>
						</tr>
					{:else}
						<tr><td colspan="6" class="a-empty">No purchase orders.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</div>

<style>
	.wide {
		max-width: 1440px;
	}
</style>
