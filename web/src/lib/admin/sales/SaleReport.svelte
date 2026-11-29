<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { load } from '../mock';
	import { aud, num, pct } from '../fmt';
	import Columns from '../Columns.svelte';

	let { id, demo }: { id: string; demo: boolean } = $props();

	type Report = {
		revenue_aud: number;
		units: number;
		orders: number;
		margin_aud: number;
		margin_pct: number;
		prior_4wk: { revenue_aud: number; units: number; margin_aud: number };
		uplift_pct: number;
		by_day: { date: string; revenue_aud: number; units: number }[];
		top: { product_title: string; units: number; revenue_aud: number; margin_aud: number }[];
	};
	let r = $state<Report | null>(null);
	let err = $state<string | null>(null);

	$effect(() => {
		load<Report>(`/sales/${id}/report`, demo)
			.then((x) => (r = x))
			.catch((e) => (err = e.message));
	});
	// Prior 4 weeks normalised to a daily rate for the overlay.
	const priorDaily = $derived(r ? Math.round(r.prior_4wk.revenue_aud / 28) : 0);
</script>

{#if err}<p class="notice err">{err}</p>{/if}
{#if r}
	<div class="kpis">
		<div><p class="label">Revenue</p><p class="k">{aud(r.revenue_aud)}</p><p class="d">prior 4 wks {aud(r.prior_4wk.revenue_aud)}</p></div>
		<div><p class="label">Units</p><p class="k">{num(r.units)}</p><p class="d">prior {num(r.prior_4wk.units)}</p></div>
		<div><p class="label">Orders</p><p class="k">{num(r.orders)}</p></div>
		<div><p class="label">Margin</p><p class="k">{aud(r.margin_aud)}</p><p class="d">{pct(r.margin_pct)} · prior {aud(r.prior_4wk.margin_aud)}</p></div>
		<div><p class="label">Uplift vs Prior 4 Wks<Info term="uplift" /></p><p class="k" class:up={r.uplift_pct > 0} class:down={r.uplift_pct < 0 && r.units > 0}>{r.units === 0 ? '—' : `${r.uplift_pct > 0 ? '+' : ''}${pct(r.uplift_pct)}`}</p></div>
	</div>
	{#if r.units === 0}<p class="notice">No sale orders yet — uplift compares against the prior 4 weeks once orders come in.</p>{/if}
	<section class="a-card" style="margin-top:20px">
		<Columns
			title="Daily Revenue vs Prior Daily Average"
			seriesLabel="Sale"
			overlayLabel="Prior 4-wk avg"
			format={aud}
			points={r.by_day.map((d) => ({ label: d.date, value: d.revenue_aud, overlay: priorDaily }))}
		/>
	</section>
	<section class="a-card" style="margin-top:20px">
		<h2>Top Products</h2>
		<div class="a-scroll">
			<table class="a-table">
				<thead><tr><th>Product</th><th class="r">Units</th><th class="r">Revenue</th><th class="r">Margin</th></tr></thead>
				<tbody>
					{#each r.top as t (t.product_title)}
						<tr class:loss={t.margin_aud < 0}><td>{t.product_title}</td><td class="r mono">{num(t.units)}</td><td class="r mono">{aud(t.revenue_aud)}</td><td class="r mono">{aud(t.margin_aud)}</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</section>
{:else if !err}
	<p class="label">Loading…</p>
{/if}
