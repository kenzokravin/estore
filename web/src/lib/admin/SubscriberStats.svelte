<script lang="ts">
	import Info from './Info.svelte';
	import TimeChart from './data/TimeChart.svelte';
	import { adm, qs } from './api';
	import { aud } from './fmt';
	import { addDays, sydneyToday } from './data/periods';

	type Stats = {
		from: string;
		to: string;
		grain: string;
		subscribers: { confirmed: number; pending: number; unsubscribed: number; bounced: number };
		period: { new: number; unsubscribed: number; net_growth: number; signups: number };
		sends: { sent: number; delivered: number; opened: number; opened_human: number; unique_clicks: number; unsubscribes: number; bounces: number; complaints: number };
		rates: { unsubscribe_pct: number | null; ctr_pct: number | null; ctor_pct: number | null; open_pct: number | null; open_human_pct: number | null; bounce_pct: number | null; complaint_pct: number | null };
		revenue: { newsletter_aud: number; orders: number };
		welcome: { signups: number; redeemed: number; rate_pct: number | null };
		growth: { t: string; new: number; unsubscribed: number }[];
		sources: { source: string; signups: number; confirmed: number }[];
	};

	const RANGES = [
		[30, '30D'],
		[90, '90D'],
		[365, '12M']
	] as const;
	const SOURCE: Record<string, string> = { popup: 'Popup', footer: 'Footer', checkout: 'Checkout', home: 'Home', affiliate_apply: 'Affiliate Apply', account: 'Account', unknown: 'Unknown' };

	let days = $state<number>(30);
	let s = $state<Stats | null>(null);
	let err = $state<string | null>(null);

	$effect(() => {
		const to = sydneyToday();
		adm
			.get<Stats>(`/subscribers/stats${qs({ from: addDays(to, -(days - 1)), to })}`)
			.then((r) => ((s = r), (err = null)))
			.catch((e) => (err = (e as Error).message));
	});

	const p = (v: number | null | undefined) => (v === null || v === undefined ? '—' : `${v}%`);
	const n = (v: number) => v.toLocaleString('en-AU');
	const money = (c: number) => aud(c);
	const maxSrc = $derived(Math.max(1, ...(s?.sources.map((x) => x.signups) ?? [1])));
</script>

<section class="ss" aria-labelledby="ss-h">
	<div class="ss-head">
		<h2 id="ss-h">Audience</h2>
		<div class="seg" role="group" aria-label="Period">
			{#each RANGES as [d, l] (d)}<button class:on={days === d} aria-pressed={days === d} onclick={() => (days = d)}>{l}</button>{/each}
		</div>
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}
	{#if s}
		<div class="kpis">
			<div><p class="label">Subscribers</p><p class="k">{n(s.subscribers.confirmed)}</p><p class="d">{n(s.subscribers.pending)} pending confirmation</p></div>
			<div>
				<p class="label">Net Growth<Info term="net_growth" /></p>
				<p class="k" class:up={s.period.net_growth > 0} class:down={s.period.net_growth < 0}>{s.period.net_growth > 0 ? '+' : ''}{n(s.period.net_growth)}</p>
				<p class="d">+{n(s.period.new)} new · −{n(s.period.unsubscribed)} left</p>
			</div>
			<div><p class="label">Click-Through<Info term="click_rate" /></p><p class="k">{p(s.rates.ctr_pct)}</p><p class="d">{n(s.sends.unique_clicks)} of {n(s.sends.delivered)} delivered</p></div>
			<div><p class="label">Click-To-Open<Info term="ctor" /></p><p class="k">{p(s.rates.ctor_pct)}</p><p class="d">Clicks ÷ opens</p></div>
			<div><p class="label">Open Rate · Approx.<Info term="open_rate" /></p><p class="k">{p(s.rates.open_pct)}</p><p class="d">{p(s.rates.open_human_pct)} excl. proxy opens</p></div>
			<div><p class="label">Unsubscribe Rate<Info term="unsubscribe_rate" /></p><p class="k">{p(s.rates.unsubscribe_pct)}</p><p class="d">{n(s.sends.unsubscribes)} from campaigns</p></div>
			<div><p class="label">Bounce · Complaint<Info term="bounce_rate" /></p><p class="k">{p(s.rates.bounce_pct)} <span class="sub">· {p(s.rates.complaint_pct)}</span></p><p class="d">{n(s.sends.bounces)} bounced · {n(s.sends.complaints)} complaints<Info term="complaint_rate" /></p></div>
			<div><p class="label">Newsletter Revenue<Info term="newsletter_revenue" /></p><p class="k">{money(s.revenue.newsletter_aud)}</p><p class="d">{n(s.revenue.orders)} orders · welcome code {p(s.welcome.rate_pct)}<Info term="welcome_redemption" /></p></div>
		</div>

		<div class="two">
			<div class="card">
				<p class="label">Growth · New vs Left</p>
				{#if s.growth.length}
					<TimeChart
						type="bar"
						height={180}
						grain={s.grain}
						title="Subscriber growth"
						labels={s.growth.map((g) => g.t)}
						series={[
							{ id: 'new', label: 'New', color: '#0a0a0a', unit: 'count', axis: 0, values: s.growth.map((g) => g.new) },
							{ id: 'left', label: 'Left', color: '#ff4f1f', unit: 'count', axis: 0, values: s.growth.map((g) => g.unsubscribed) }
						]}
					/>
				{/if}
				<p class="legend"><span class="sw" style="background:#0a0a0a"></span>New confirmed <span class="sw" style="background:#ff4f1f"></span>Unsubscribed / bounced</p>
			</div>
			<div class="card">
				<p class="label">Sign-Ups By Source</p>
				<ul class="src">
					{#each s.sources as x (x.source)}
						<li>
							<span class="sn">{SOURCE[x.source] ?? x.source.replace(/_/g, ' ')}</span>
							<span class="bar"><span style="width:{(x.signups / maxSrc) * 100}%"></span></span>
							<span class="sv">{n(x.signups)}</span>
						</li>
					{:else}
						<li class="none">No sign-ups in this period.</li>
					{/each}
				</ul>
			</div>
		</div>
	{:else if !err}
		<div class="skel" aria-hidden="true"></div>
	{/if}
</section>

<style>
	.ss {
		margin-bottom: 28px;
	}
	.ss-head {
		display: flex;
		justify-content: space-between;
		align-items: center;
		margin-bottom: 12px;
	}
	.ss-head h2 {
		font-size: 18px;
	}
	.seg {
		display: inline-flex;
		border: 1px solid var(--grey-3);
	}
	.seg button {
		height: 30px;
		padding: 0 12px;
		border: 0;
		border-right: 1px solid var(--grey-3);
		background: var(--white);
		font-family: var(--font-body);
		font-size: 11px;
		font-weight: 500;
		letter-spacing: 0.06em;
		cursor: pointer;
	}
	.seg button:last-child {
		border-right: 0;
	}
	.seg button.on {
		background: var(--ink);
		color: var(--white);
	}
	.kpis {
		grid-template-columns: repeat(4, minmax(0, 1fr));
	}
	.kpis .k {
		font-family: var(--font-head);
		font-weight: 600;
		font-size: 24px;
		margin-top: 6px;
		font-variant-numeric: tabular-nums;
	}
	.kpis .k .sub {
		font-size: 16px;
		color: var(--grey-2);
	}
	.kpis .d {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
	}
	.two {
		display: grid;
		grid-template-columns: 3fr 2fr;
		gap: 16px;
	}
	.card {
		border: 1px solid var(--grey-3);
		padding: 14px 16px;
		display: grid;
		gap: 8px;
		align-content: start;
	}
	.card .label {
		margin: 0;
	}
	.legend {
		margin: 0;
		font-size: 11px;
		color: var(--grey-2);
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.legend .sw {
		width: 8px;
		height: 8px;
		margin-left: 8px;
	}
	.legend .sw:first-child {
		margin-left: 0;
	}
	.src {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 8px;
	}
	.src li {
		display: grid;
		grid-template-columns: 110px 1fr 48px;
		gap: 10px;
		align-items: center;
		font-size: 12px;
	}
	.sn {
		text-transform: capitalize;
	}
	.bar {
		height: 8px;
		background: var(--grey-1);
	}
	.bar span {
		display: block;
		height: 100%;
		background: var(--ink);
	}
	.sv {
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.none {
		color: var(--grey-2);
	}
	.skel {
		height: 240px;
		background: var(--grey-1);
	}
	@media (max-width: 1000px) {
		.kpis {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.two {
			grid-template-columns: 1fr;
		}
	}
</style>
