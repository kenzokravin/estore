<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { page } from '$app/state';
	import { qs } from '$lib/admin/api';
	import { canWrite } from '$lib/admin/roles';
	import Tabs from '$lib/admin/Tabs.svelte';
	import Pnl from '$lib/admin/finance/Pnl.svelte';
	import UnitEconomics from '$lib/admin/finance/UnitEconomics.svelte';
	import Sku from '$lib/admin/finance/Sku.svelte';
	import Gst from '$lib/admin/finance/Gst.svelte';
	import Reconciliation from '$lib/admin/finance/Reconciliation.svelte';
	import Disputes from '$lib/admin/finance/Disputes.svelte';
	import Expenses from '$lib/admin/finance/Expenses.svelte';

	let { data } = $props();

	let tab = $state(page.url.searchParams.get('tab') ?? 'pnl');
	$effect(() => {
		const u = new URL(location.href);
		if (u.searchParams.get('tab') !== tab) {
			u.searchParams.set('tab', tab);
			history.replaceState(history.state, '', u);
		}
	});

	// Period presets (Sydney-local dates are fine at day granularity).
	const iso = (d: Date) => d.toISOString().slice(0, 10);
	const now = new Date();
	const presets: Record<string, () => [string, string]> = {
		month: () => [iso(new Date(now.getFullYear(), now.getMonth(), 1)), iso(now)],
		last_month: () => [iso(new Date(now.getFullYear(), now.getMonth() - 1, 1)), iso(new Date(now.getFullYear(), now.getMonth(), 0))],
		quarter: () => [iso(new Date(now.getFullYear(), Math.floor(now.getMonth() / 3) * 3, 1)), iso(now)],
		fy: () => {
			const y = now.getMonth() >= 6 ? now.getFullYear() : now.getFullYear() - 1;
			return [`${y}-07-01`, iso(now)];
		},
		d30: () => [iso(new Date(Date.now() - 30 * 864e5)), iso(now)]
	};
	let preset = $state('d30');
	let from = $state(presets.d30()[0]);
	let to = $state(presets.d30()[1]);
	function pick(p: string) {
		preset = p;
		if (p !== 'custom') [from, to] = presets[p]();
	}
	const periodTabs = ['pnl', 'unit', 'sku', 'recon', 'expenses', 'exports'];
</script>

<div class="a-page wide">
	<header class="a-head">
		<div><p class="label">Money · AUD ex GST unless noted</p><h1>Finance</h1></div>
		{#if periodTabs.includes(tab)}
			<div class="a-filters" style="margin:0">
				<label class="field">
					<span>Period</span>
					<select value={preset} onchange={(e) => pick(e.currentTarget.value)}>
						<option value="d30">Last 30 Days</option>
						<option value="month">This Month</option>
						<option value="last_month">Last Month</option>
						<option value="quarter">This Quarter</option>
						<option value="fy">This Financial Year</option>
						<option value="custom">Custom</option>
					</select>
				</label>
				<label class="field"><span>From</span><input type="date" bind:value={from} onchange={() => (preset = 'custom')} /></label>
				<label class="field"><span>To</span><input type="date" bind:value={to} onchange={() => (preset = 'custom')} /></label>
			</div>
		{/if}
	</header>

	<Tabs
		tabs={[
			{ id: 'pnl', label: 'P&L' },
			{ id: 'unit', label: 'Unit Economics' },
			{ id: 'sku', label: 'SKU Profitability' },
			{ id: 'gst', label: 'GST / BAS' },
			{ id: 'recon', label: 'Reconciliation' },
			{ id: 'disputes', label: 'Disputes' },
			{ id: 'expenses', label: 'Expenses' },
			{ id: 'exports', label: 'Exports' }
		]}
		bind:value={tab}
	/>

	{#if tab === 'pnl'}<Pnl demo={data.demo} {from} {to} />
	{:else if tab === 'unit'}<UnitEconomics demo={data.demo} {from} {to} />
	{:else if tab === 'sku'}<Sku demo={data.demo} {from} {to} />
	{:else if tab === 'gst'}<Gst demo={data.demo} />
	{:else if tab === 'recon'}<Reconciliation demo={data.demo} {from} {to} />
	{:else if tab === 'disputes'}<Disputes demo={data.demo} />
	{:else if tab === 'expenses'}<Expenses demo={data.demo} {from} {to} writable={canWrite(data.me?.role, 'finance')} />
	{:else if tab === 'exports'}
		<div class="exports">
			{#each [['pnl', 'Profit & Loss', 'One row per P&L line, current and prior period.'], ['ledger', 'General Ledger', 'Every ledger entry: date, account, debit, credit, source. Xero-friendly columns.'], ['expenses', 'Expenses', 'Date, contact, description, account, amount, tax amount, tax type — matches Xero bill import.']] as [k, t, d] (k)}
				<section class="a-card">
					<h2>{t}{#if k === 'ledger'}<Info term="ledger" />{:else}<Info term="csv_export" />{/if}</h2>
					<p>{d}</p>
					<a class="btn ghost a-btn" href="/api/admin/finance/export/{k}.csv{qs({ from, to })}">Download CSV</a>
				</section>
			{/each}
		</div>
	{/if}
</div>

<style>
	.wide {
		max-width: 1440px;
	}
	.exports {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
		gap: 20px;
	}
	.exports p {
		margin: 0;
		font-size: 14px;
		color: #3a3a38;
	}
</style>
