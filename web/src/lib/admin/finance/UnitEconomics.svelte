<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { load } from '../mock';
	import { qs } from '../api';
	import { aud, num, pct } from '../fmt';
	import Bars from '../Bars.svelte';

	let { demo, from, to }: { demo: boolean; from: string; to: string } = $props();

	type U = {
		aov_aud: number;
		units_per_order: number;
		cogs_per_order_aud: number;
		gross_margin_pct: number;
		contribution_per_order_aud: number;
		ltv_aud: number;
		repeat_rate_pct: number;
		payback_months: number | null;
		cac_by_channel: { channel: string; spend_aud: number; new_customers: number; cac_aud: number; ltv_cac: number | null }[];
	};
	let u = $state<U | null>(null);
	let err = $state<string | null>(null);
	$effect(() => {
		load<U>(`/finance/unit-economics${qs({ from, to })}`, demo)
			.then((x) => (u = x))
			.catch((e) => (err = e.message));
	});
</script>

{#if err}<p class="notice err">{err}</p>{/if}
{#if u}
	<div class="kpis">
		<div><p class="label">AOV<Info term="aov" /></p><p class="k">{aud(u.aov_aud)}</p></div>
		<div><p class="label">Units / Order<Info term="units_per_order" /></p><p class="k">{u.units_per_order.toFixed(2)}</p></div>
		<div><p class="label">COGS / Order<Info term="cogs_per_order" /></p><p class="k">{aud(u.cogs_per_order_aud)}</p></div>
		<div><p class="label">Gross Margin<Info term="gross_margin" /></p><p class="k">{pct(u.gross_margin_pct)}</p></div>
		<div><p class="label">Contribution / Order<Info term="contribution_per_order" /></p><p class="k">{aud(u.contribution_per_order_aud)}</p></div>
		<div><p class="label">LTV<Info term="ltv" /></p><p class="k">{aud(u.ltv_aud)}</p><p class="d">avg lifetime contribution</p></div>
		<div><p class="label">Repeat Rate<Info term="repeat_rate" /></p><p class="k">{pct(u.repeat_rate_pct)}</p></div>
		<div><p class="label">CAC Payback<Info term="payback" /></p><p class="k">{u.payback_months == null ? '—' : `${u.payback_months.toFixed(1)} mo`}</p></div>
	</div>
	<div class="two">
		<section class="a-card">
			<h2>CAC by Channel</h2>
			<div class="a-scroll">
				<table class="a-table">
					<thead><tr><th>Channel<Info term="channel" /></th><th class="r">Spend</th><th class="r">New Customers<Info term="first_touch" /></th><th class="r">CAC<Info term="cac" /></th><th class="r">LTV : CAC<Info term="ltv_cac" /></th></tr></thead>
					<tbody>
						{#each u.cac_by_channel as c (c.channel)}
							<tr>
								<td>{c.channel}</td>
								<td class="r mono">{aud(c.spend_aud)}</td>
								<td class="r mono">{num(c.new_customers)}</td>
								<td class="r mono">{c.spend_aud ? aud(c.cac_aud) : '—'}</td>
								<td class="r mono" class:down={c.ltv_cac != null && c.ltv_cac < 3}>{c.ltv_cac == null ? '∞' : `${c.ltv_cac.toFixed(1)}×`}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<p class="fn">CAC = expenses tagged to a channel ÷ new customers whose first touch was that channel. Below 3× is flagged.</p>
		</section>
		<section class="a-card">
			<h2>CAC (lower is better)</h2>
			<Bars format={aud} rows={u.cac_by_channel.filter((c) => c.spend_aud).map((c) => ({ label: c.channel, value: c.cac_aud, accent: c.ltv_cac != null && c.ltv_cac < 3 }))} />
		</section>
	</div>
{/if}

<style>
	.two {
		display: grid;
		grid-template-columns: 1.3fr 1fr;
		gap: 20px;
		align-items: start;
	}
	.fn {
		font-size: 12px;
		color: var(--grey-2);
		margin: 0;
	}
	@media (max-width: 1100px) {
		.two {
			grid-template-columns: 1fr;
		}
	}
</style>
