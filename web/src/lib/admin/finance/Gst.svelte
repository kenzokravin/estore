<script lang="ts">
	import { date } from '$lib/admin/fmt';
	import Info from '$lib/admin/Info.svelte';
	import { load } from '../mock';
	import { qs } from '../api';
	import { aud } from '../fmt';

	let { demo }: { demo: boolean } = $props();

	type G = {
		quarter: string;
		from: string;
		to: string;
		g1_aud: number;
		a1_aud: number;
		b1_aud: number;
		net_payable_aud: number;
		lines: { date: string; type: 'sale' | 'refund' | 'expense'; ref: string; amount_aud: number; gst_aud: number }[];
	};

	// Last 6 Australian quarters (calendar quarters; BAS Q1 = Jul–Sep is labelled by FY in the api CSV).
	const quarters = (() => {
		const out: string[] = [];
		const d = new Date();
		let y = d.getFullYear();
		let q = Math.floor(d.getMonth() / 3) + 1;
		for (let i = 0; i < 6; i++) {
			out.push(`${y}-Q${q}`);
			q--;
			if (q === 0) {
				q = 4;
				y--;
			}
		}
		return out;
	})();
	let quarter = $state(quarters[0]);
	let g = $state<G | null>(null);
	let err = $state<string | null>(null);
	$effect(() => {
		load<G>(`/finance/gst${qs({ quarter })}`, demo)
			.then((x) => (g = x))
			.catch((e) => (err = e.message));
	});
</script>

<div class="a-filters">
	<label class="field"><span>Quarter</span><select bind:value={quarter}>{#each quarters as q (q)}<option>{q}</option>{/each}</select></label>
	<a class="btn ghost a-btn" href="/api/admin/finance/gst.csv{qs({ quarter })}">Download CSV</a>
</div>
{#if err}<p class="notice err">{err}</p>{/if}
{#if g}
	<div class="bas">
		<div><span class="code mono">G1</span><span>Total sales (incl. GST)<Info term="g1" /></span><strong class="mono">{aud(g.g1_aud)}</strong></div>
		<div><span class="code mono">1A</span><span>GST on sales<Info term="a1" /></span><strong class="mono">{aud(g.a1_aud)}</strong></div>
		<div><span class="code mono">1B</span><span>GST on purchases<Info term="b1" /></span><strong class="mono">{aud(g.b1_aud)}</strong></div>
		<div class="net"><span class="code mono">NET</span><span>{g.net_payable_aud >= 0 ? 'Payable to ATO' : 'Refund from ATO'}<Info term="bas_net" /></span><strong class="mono">{aud(Math.abs(g.net_payable_aud))}</strong></div>
	</div>
	<p class="fn">BAS<Info term="bas" /> period {date(g.from)} → {date(g.to)}. Figures from the ledger; check with your accountant before lodging.</p>
	<section class="a-card">
		<h2>Lines</h2>
		<div class="a-scroll">
			<table class="a-table">
				<thead><tr><th>Date</th><th>Type</th><th>Ref</th><th class="r">Amount</th><th class="r">GST<Info term="gst" /></th></tr></thead>
				<tbody>
					{#each g.lines as l, i (i)}
						<tr><td class="mono">{date(l.date)}</td><td><span class="pill">{l.type}</span></td><td class="mono">{l.ref}</td><td class="r mono">{aud(l.amount_aud)}</td><td class="r mono">{aud(l.gst_aud)}</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</section>
{/if}

<style>
	.bas {
		display: grid;
		border: 1px solid var(--ink);
		margin-bottom: 10px;
	}
	.bas div {
		display: grid;
		grid-template-columns: 70px 1fr auto;
		gap: 16px;
		align-items: center;
		padding: 14px 16px;
		border-bottom: 1px solid var(--grey-3);
	}
	.bas div:last-child {
		border-bottom: 0;
	}
	.bas .net {
		background: var(--ink);
		color: var(--white);
	}
	.code {
		font-size: 12px;
		color: var(--grey-2);
	}
	.bas .net :global(.i) {
		color: var(--grey-3);
	}
	.bas .net :global(.i:hover),
	.bas .net :global(.i:focus-visible),
	.bas .net :global(.i.on) {
		color: var(--white);
	}
	.net .code {
		color: var(--grey-3);
	}
	strong {
		font-size: 18px;
	}
	.fn {
		font-size: 12px;
		color: var(--grey-2);
		margin: 0 0 20px;
	}
</style>
