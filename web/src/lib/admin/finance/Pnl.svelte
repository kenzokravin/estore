<script lang="ts">
	import { date } from '$lib/admin/fmt';
	import Info from '$lib/admin/Info.svelte';
	import { load } from '../mock';
	import { qs } from '../api';
	import { aud, delta, pct } from '../fmt';
	import Columns from '../Columns.svelte';
	import Bars from '../Bars.svelte';
	import type { Term } from '../glossary';

	let { demo, from, to }: { demo: boolean; from: string; to: string } = $props();

	type P = {
		revenue_ex_gst_aud: number;
		refunds_aud: number;
		discounts_aud: number;
		net_revenue_aud: number;
		cogs_aud: number;
		gross_profit_aud: number;
		stripe_fees_aud: number;
		shipping_cost_aud: number;
		commission_aud: number;
		contribution_aud: number;
		expenses: { category: string; amount_aud: number }[];
		expenses_total_aud: number;
		net_profit_aud: number;
	};
	type Res = {
		period: { from: string; to: string };
		prior: { from: string; to: string };
		current: P;
		previous: P;
		series: { month: string; net_revenue_aud: number; gross_profit_aud: number; net_profit_aud: number }[];
	};
	let r = $state<Res | null>(null);
	let err = $state<string | null>(null);

	$effect(() => {
		load<Res>(`/finance/pnl${qs({ from, to, compare: 'prior' })}`, demo)
			.then((x) => ((r = x), (err = null)))
			.catch((e) => (err = e.message));
	});

	type Line = { label: string; key: keyof P | null; sign: 1 | -1; kind: 'line' | 'sub' | 'total'; cat?: string; term?: Term };
	const LINES: Line[] = [
		{ label: 'Revenue (ex GST)', key: 'revenue_ex_gst_aud', sign: 1, kind: 'line', term: 'revenue_ex_gst' },
		{ label: 'Refunds', key: 'refunds_aud', sign: -1, kind: 'line' },
		{ label: 'Discounts', key: 'discounts_aud', sign: -1, kind: 'line' },
		{ label: 'Net Revenue', key: 'net_revenue_aud', sign: 1, kind: 'sub', term: 'net_revenue' },
		{ label: 'Cost of Goods Sold', key: 'cogs_aud', sign: -1, kind: 'line', term: 'cogs' },
		{ label: 'Gross Profit', key: 'gross_profit_aud', sign: 1, kind: 'sub', term: 'gross_profit' },
		{ label: 'Stripe Fees', key: 'stripe_fees_aud', sign: -1, kind: 'line', term: 'stripe_fees' },
		{ label: 'Shipping Cost', key: 'shipping_cost_aud', sign: -1, kind: 'line', term: 'shipping_cost' },
		{ label: 'Affiliate Commission', key: 'commission_aud', sign: -1, kind: 'line', term: 'commission' },
		{ label: 'Contribution Margin', key: 'contribution_aud', sign: 1, kind: 'sub', term: 'contribution' }
	];
	const v = (p: P, l: Line) => (l.key ? (p[l.key] as number) : (p.expenses.find((e) => e.category === l.cat)?.amount_aud ?? 0));
	const lines = $derived<Line[]>(
		r
			? [
					...LINES,
					...r.current.expenses.map((e) => ({ label: e.category, key: null, sign: -1 as const, kind: 'line' as const, cat: e.category })),
					{ label: 'Total Expenses', key: 'expenses_total_aud', sign: -1, kind: 'sub' },
					{ label: 'Net Profit', key: 'net_profit_aud', sign: 1, kind: 'total', term: 'net_profit' }
				]
			: []
	);
	const margin = (n: number) => (r && r.current.net_revenue_aud ? (n / r.current.net_revenue_aud) * 100 : null);
	const d = (cur: number, prev: number, sign: number) => {
		const x = delta(cur, prev);
		if (x == null) return { t: '—', good: null };
		// For cost lines, an increase is bad.
		return { t: `${x > 0 ? '+' : ''}${x.toFixed(1)}%`, good: (x > 0) === (sign > 0) };
	};
</script>

{#if err}<p class="notice err">{err}</p>{/if}
{#if r}
	{@const c = r.current}
	{@const p = r.previous}
	<div class="kpis">
		<div><p class="label">Net Revenue<Info term="net_revenue" /></p><p class="k">{aud(c.net_revenue_aud)}</p><p class="d">{d(c.net_revenue_aud, p.net_revenue_aud, 1).t} vs prior</p></div>
		<div><p class="label">Gross Profit<Info term="gross_profit" /></p><p class="k">{aud(c.gross_profit_aud)}</p><p class="d">{pct(margin(c.gross_profit_aud))} margin</p></div>
		<div><p class="label">Contribution<Info term="contribution" /></p><p class="k">{aud(c.contribution_aud)}</p><p class="d">{pct(margin(c.contribution_aud))} margin</p></div>
		<div><p class="label">Net Profit<Info term="net_profit" /></p><p class="k" class:down={c.net_profit_aud < 0}>{aud(c.net_profit_aud)}</p><p class="d">{pct(margin(c.net_profit_aud))} margin · {d(c.net_profit_aud, p.net_profit_aud, 1).t}</p></div>
	</div>

	<div class="two">
		<section class="a-card">
			<h2>Profit & Loss</h2>
			<div class="a-scroll">
				<table class="a-table pl">
					<thead>
						<tr><th>Line</th><th class="r">{date(r.period.from)} → {date(r.period.to)}</th><th class="r">% Net Rev</th><th class="r">Prior</th><th class="r">Change</th></tr>
					</thead>
					<tbody>
						{#each lines as l (l.label)}
							{@const cur = v(c, l)}
							{@const prev = v(p, l)}
							{@const ch = d(cur, prev, l.sign)}
							<tr class={l.kind}>
								<td class:ind={l.kind === 'line'}>{l.label}{#if l.term}<Info term={l.term} />{/if}</td>
								<td class="r mono">{l.sign < 0 && l.kind === 'line' ? aud(-cur) : aud(cur)}</td>
								<td class="r mono">{pct(margin(cur))}</td>
								<td class="r mono g">{l.sign < 0 && l.kind === 'line' ? aud(-prev) : aud(prev)}</td>
								<td class="r mono" class:up={ch.good === true} class:down={ch.good === false}>{ch.t}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>
		<div class="a-stack">
			<section class="a-card">
				<Columns
					title="Net Profit by Month"
					seriesLabel="Net profit"
					overlayLabel="Gross profit"
					format={aud}
					points={r.series.map((s) => ({ label: s.month, value: s.net_profit_aud, overlay: s.gross_profit_aud }))}
				/>
			</section>
			<section class="a-card">
				<h2>Where Net Revenue Goes</h2>
				<Bars
					format={aud}
					rows={[
						{ label: 'COGS', value: c.cogs_aud },
						{ label: 'Fees + Shipping', value: c.stripe_fees_aud + c.shipping_cost_aud },
						{ label: 'Commission', value: c.commission_aud },
						{ label: 'Expenses', value: c.expenses_total_aud },
						{ label: 'Net Profit', value: c.net_profit_aud, accent: true }
					]}
				/>
			</section>
		</div>
	</div>
{:else if !err}
	<p class="label">Loading…</p>
{/if}

<style>
	.two {
		display: grid;
		grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr);
		gap: 20px;
		align-items: start;
	}
	.pl td {
		padding-top: 8px;
		padding-bottom: 8px;
	}
	.pl .ind {
		padding-left: 16px;
		color: #3a3a38;
	}
	.pl tr.sub td {
		font-weight: 600;
		border-top: 1px solid var(--ink);
	}
	.pl tr.total td {
		font-weight: 700;
		font-size: 15px;
		border-top: 2px solid var(--ink);
		border-bottom: 2px solid var(--ink);
	}
	.g {
		color: var(--grey-2);
	}
	@media (max-width: 1100px) {
		.two {
			grid-template-columns: 1fr;
		}
	}
</style>
