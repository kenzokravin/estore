<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { load } from '../mock';
	import { qs } from '../api';
	import { aud, num, pct } from '../fmt';
	import type { Term } from '../glossary';

	let { demo, from, to }: { demo: boolean; from: string; to: string } = $props();

	type Row = {
		variant_id: string;
		sku: string;
		product_title: string;
		variant_label: string;
		units: number;
		net_revenue_aud: number;
		cogs_aud: number;
		fees_aud: number;
		discounts_aud: number;
		gross_margin_aud: number;
		gross_margin_pct: number;
		contribution_aud: number;
		contribution_pct: number;
	};
	let rows = $state<Row[]>([]);
	let err = $state<string | null>(null);
	let sort = $state<keyof Row>('contribution_aud');
	let dir = $state<1 | -1>(-1);

	$effect(() => {
		load<{ items: Row[] }>(`/finance/sku${qs({ from, to })}`, demo)
			.then((x) => (rows = x.items))
			.catch((e) => (err = e.message));
	});
	const sorted = $derived([...rows].sort((a, b) => ((a[sort] as number) - (b[sort] as number)) * dir));
	const tot = $derived(
		rows.reduce(
			(t, r) => ({ units: t.units + r.units, rev: t.rev + r.net_revenue_aud, cogs: t.cogs + r.cogs_aud, fees: t.fees + r.fees_aud, disc: t.disc + r.discounts_aud, gm: t.gm + r.gross_margin_aud, cm: t.cm + r.contribution_aud }),
			{ units: 0, rev: 0, cogs: 0, fees: 0, disc: 0, gm: 0, cm: 0 }
		)
	);
	function by(k: keyof Row) {
		if (sort === k) dir = dir === 1 ? -1 : 1;
		else {
			sort = k;
			dir = -1;
		}
	}
	const cols: [keyof Row, string, Term?][] = [
		['units', 'Units'],
		['net_revenue_aud', 'Net Revenue', 'net_revenue'],
		['cogs_aud', 'COGS', 'cogs'],
		['fees_aud', 'Fees', 'stripe_fees'],
		['discounts_aud', 'Discounts'],
		['gross_margin_aud', 'Gross Margin', 'gross_profit'],
		['gross_margin_pct', 'GM %', 'gross_margin'],
		['contribution_aud', 'Contribution', 'contribution'],
		['contribution_pct', 'CM %', 'contribution']
	];
</script>

{#if err}<p class="notice err">{err}</p>{/if}
<div class="scroll">
	<table class="a-table">
		<thead>
			<tr>
				<th>SKU<Info term="sku" /></th>
				{#each cols as [k, l, t] (k)}
					<th class="r" aria-sort={sort === k ? (dir === 1 ? 'ascending' : 'descending') : 'none'}><button class="sort" onclick={() => by(k)}>{l}{sort === k ? (dir === 1 ? ' ↑' : ' ↓') : ''}</button>{#if t}<Info term={t} />{/if}</th>
				{/each}
			</tr>
		</thead>
		<tbody>
			{#each sorted as r (r.variant_id)}
				<tr class:loss={r.contribution_aud < 0}>
					<td>{r.product_title} — {r.variant_label}<br /><span class="mono label">{r.sku}</span></td>
					<td class="r mono">{num(r.units)}</td>
					<td class="r mono">{aud(r.net_revenue_aud)}</td>
					<td class="r mono">{aud(r.cogs_aud)}</td>
					<td class="r mono">{aud(r.fees_aud)}</td>
					<td class="r mono">{aud(r.discounts_aud)}</td>
					<td class="r mono">{aud(r.gross_margin_aud)}</td>
					<td class="r mono">{pct(r.gross_margin_pct)}</td>
					<td class="r mono">{aud(r.contribution_aud)}</td>
					<td class="r mono">{pct(r.contribution_pct)}</td>
				</tr>
			{/each}
		</tbody>
		<tfoot>
			<tr>
				<td>Total</td><td class="r mono">{num(tot.units)}</td><td class="r mono">{aud(tot.rev)}</td><td class="r mono">{aud(tot.cogs)}</td><td class="r mono">{aud(tot.fees)}</td><td class="r mono">{aud(tot.disc)}</td>
				<td class="r mono">{aud(tot.gm)}</td><td class="r mono">{pct(tot.rev ? (tot.gm / tot.rev) * 100 : null)}</td><td class="r mono">{aud(tot.cm)}</td><td class="r mono">{pct(tot.rev ? (tot.cm / tot.rev) * 100 : null)}</td>
			</tr>
		</tfoot>
	</table>
</div>

<style>
	.scroll {
		overflow-x: auto;
	}
	.sort {
		border: 0;
		background: none;
		font: inherit;
		color: inherit;
		letter-spacing: inherit;
		text-transform: inherit;
		cursor: pointer;
		padding: 0;
	}
</style>
