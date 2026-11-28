<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import Icon from '$lib/admin/Icon.svelte';
	import TimeChart, { type ChartSeries } from '$lib/admin/data/TimeChart.svelte';
	import { adm, qs } from '$lib/admin/api';
	import { aud, num, pct, dt } from '$lib/admin/fmt';

	type Tier = {
		tier: 1 | 2;
		label: string;
		orders: number;
		revenue_aud: number;
		conversion_pct: number | null;
		links?: number;
		paid?: number;
		failed?: number;
		abandoned?: number;
		sessions?: number;
		completed?: number;
		canceled?: number;
	};
	type Dash = {
		from: string;
		to: string;
		totals: { orders: number; revenue_aud: number; share_of_orders_pct: number | null; share_of_revenue_pct: number | null; aov_aud: number | null; failures: number };
		tiers: Tier[];
		platforms: { id: string; name: string; status: string; sessions: number; completed: number; orders: number; revenue_aud: number; conversion_pct: number | null }[];
		agents: { agent: string; links: number; paid: number; revenue_aud: number; failed: number; conversion_pct: number | null }[];
		top_products: { slug: string | null; title: string; units: number; revenue_aud: number }[];
		problems: { kind: 'failed' | 'abandoned'; at: string; tier: 1 | 2; who: string | null; code: string; ref: string | null; total_aud: number | null }[];
		traffic: { agent: string; hits: number; endpoints: Record<string, number> }[];
		series: { grain: string; labels: string[]; tier1_orders: number[]; tier2_orders: number[]; revenue_aud: number[]; links: number[]; hits: number[] };
	};

	const PERIODS = [
		{ key: '7d', label: '7D', days: 7 },
		{ key: '30d', label: '30D', days: 30 },
		{ key: '90d', label: '90D', days: 90 },
		{ key: '12m', label: '12M', days: 365 }
	] as const;
	const CODES: Record<string, string> = {
		payment_declined: 'Payment declined',
		payments_unavailable: 'Payments unavailable',
		stripe_error: 'Stripe error',
		not_ready: 'Session not ready',
		not_found: 'Session not found',
		conflict: 'Conflict (already paying)',
		internal: 'Server error',
		invalid_request: 'Invalid request',
		link_expired_unpaid: 'Link expired unpaid',
		session_not_ready_for_payment: 'Session left incomplete',
		session_ready_for_payment: 'Ready, never paid',
		session_in_progress: 'Stuck in payment'
	};

	let period = $state<(typeof PERIODS)[number]['key']>('30d');
	let view = $state<'orders' | 'traffic'>('orders');
	let d = $state<Dash | null>(null);
	let err = $state<string | null>(null);
	let loading = $state(false);

	const sydToday = () => new Date().toLocaleDateString('en-CA', { timeZone: 'Australia/Sydney' });
	function range(days: number) {
		const to = sydToday();
		const f = new Date(`${to}T00:00:00Z`);
		f.setUTCDate(f.getUTCDate() - (days - 1));
		return { from: f.toISOString().slice(0, 10), to };
	}

	async function refresh() {
		loading = true;
		err = null;
		try {
			const days = PERIODS.find((p) => p.key === period)!.days;
			d = await adm.get<Dash>(`/agents/dashboard${qs(range(days))}`);
		} catch (e) {
			err = (e as Error).message;
		} finally {
			loading = false;
		}
	}
	$effect(() => {
		void period;
		refresh();
	});

	const t1 = $derived(d?.tiers.find((t) => t.tier === 1));
	const t2 = $derived(d?.tiers.find((t) => t.tier === 2));
	const series = $derived.by<ChartSeries[]>(() => {
		if (!d) return [];
		const s = d.series;
		return view === 'orders'
			? [
					{ id: 't1', label: 'Tier 1 Orders', color: '#0a0a0a', unit: 'count', axis: 0, values: s.tier1_orders },
					{ id: 't2', label: 'Tier 2 Orders', color: '#8a8a86', unit: 'count', axis: 0, values: s.tier2_orders },
					{ id: 'rev', label: 'Agent Revenue', color: '#ff4f1f', unit: 'aud', axis: 1, values: s.revenue_aud }
				]
			: [
					{ id: 'hits', label: 'Agent Requests', color: '#0a0a0a', unit: 'count', axis: 0, values: s.hits },
					{ id: 'links', label: 'Checkout Links', color: '#ff4f1f', unit: 'count', axis: 1, values: s.links }
				];
	});
	const maxHits = $derived(Math.max(1, ...(d?.traffic.map((t) => t.hits) ?? [1])));
	const plural = (n: number | undefined, w: string) => `${num(n ?? 0)} ${w}${n === 1 ? '' : 's'}`;
	const EP: Record<string, string> = { llms_txt: 'llms.txt', feed_xml: 'feed.xml', acp: 'ACP', index: 'Index', catalog: 'Catalog' };
	const epLabel = (k: string) =>
		EP[k] ?? (k.startsWith('mcp:') ? `MCP ${k.slice(4).replace(/_/g, ' ')}` : k.replace(/_/g, ' ').replace(/^./, (c) => c.toUpperCase()));
	const topEndpoints = (e: Record<string, number>) =>
		Object.entries(e)
			.sort((a, b) => b[1] - a[1])
			.slice(0, 3)
			.map(([k, v]) => `${epLabel(k)} ${num(v)}`)
			.join(' · ');
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Agents</p><h1>Agent Dashboard</h1></div>
		<div class="actions">
			<div class="chips seg" role="group" aria-label="Period">
				{#each PERIODS as p (p.key)}
					<button type="button" class:on={period === p.key} aria-pressed={period === p.key} onclick={() => (period = p.key)}>{p.label}</button>
				{/each}
			</div>
			<a class="btn ghost a-btn" href="/admin/agents/platforms"><Icon name="plug" size={14} />&nbsp;Platforms</a>
			<a class="btn ghost a-btn" href="/admin/agents/feed"><Icon name="feed" size={14} />&nbsp;Feed Quality</a>
		</div>
	</header>

	{#if err}<p class="notice err" role="alert">{err}</p>{/if}

	{#if d}
		<div class="kpis" class:dim={loading}>
			<div>
				<p class="label">Agent Orders<Info term="agent_tiers" /></p>
				<p class="k">{num(d.totals.orders)}</p>
				<p class="d">{pct(d.totals.share_of_orders_pct)} of all paid orders</p>
			</div>
			<div>
				<p class="label">Agent Revenue</p>
				<p class="k">{aud(d.totals.revenue_aud)}</p>
				<p class="d">{pct(d.totals.share_of_revenue_pct)} of revenue · AOV {aud(d.totals.aov_aud)}</p>
			</div>
			<div>
				<p class="label">Link → Paid<Info term="link_conversion" /></p>
				<p class="k">{pct(t1?.conversion_pct)}</p>
				<p class="d">{num(t1?.paid)} paid of {num(t1?.links)} links · {num(t1?.abandoned)} expired</p>
			</div>
			<div>
				<p class="label">Session Conversion<Info term="session_conversion" /></p>
				<p class="k">{pct(t2?.conversion_pct)}</p>
				<p class="d">{num(t2?.completed)} of {num(t2?.sessions)} ACP sessions</p>
			</div>
			<div>
				<p class="label">Failed Checkouts</p>
				<p class="k" class:down={d.totals.failures > 0}>{num(d.totals.failures)}</p>
				<p class="d"><a href="#problems">See List</a></p>
			</div>
		</div>

		<section class="a-card chart">
			<div class="chart-head">
				<h2>{view === 'orders' ? 'Agent Orders & Revenue' : 'Agent Traffic & Checkout Links'}</h2>
				<div class="chips seg" role="group" aria-label="Chart">
					<button type="button" class:on={view === 'orders'} aria-pressed={view === 'orders'} onclick={() => (view = 'orders')}>Orders</button>
					<button type="button" class:on={view === 'traffic'} aria-pressed={view === 'traffic'} onclick={() => (view = 'traffic')}>Traffic</button>
				</div>
			</div>
			<TimeChart {series} labels={d.series.labels} grain="day" type={view === 'orders' ? 'bar' : 'line'} height={260} title="Agent activity" />
			<p class="legend">
				{#each series as s (s.id)}<span><span class="sw" style="background:{s.color}"></span>{s.label}</span>{/each}
			</p>
		</section>

		<div class="two">
			<section class="a-card">
				<h2>By Tier</h2>
				<div class="scroll">
					<table class="a-table">
						<thead><tr><th>Tier</th><th class="r">Orders</th><th class="r">Revenue</th><th class="r">Started</th><th class="r">Conversion</th></tr></thead>
						<tbody>
							{#each d.tiers as t (t.tier)}
								<tr>
									<td><span class="pill">Tier {t.tier}</span> {t.label}<Info term={t.tier === 1 ? 'tier1' : 'tier2'} /></td>
									<td class="r mono">{num(t.orders)}</td>
									<td class="r mono">{aud(t.revenue_aud)}</td>
									<td class="r mono">{plural(t.tier === 1 ? t.links : t.sessions, t.tier === 1 ? 'link' : 'session')}</td>
									<td class="r mono">{pct(t.conversion_pct)}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</section>

			<section class="a-card">
				<h2>By Platform · Tier 2<Info term="agent_platform" /></h2>
				<div class="scroll">
					<table class="a-table">
						<thead><tr><th>Platform</th><th class="r">Sessions</th><th class="r">Orders</th><th class="r">Revenue</th><th class="r">Conversion</th></tr></thead>
						<tbody>
							{#each d.platforms as p (p.id)}
								<tr>
									<td>{p.name} {#if p.status !== 'active'}<span class="pill off">Revoked</span>{/if}</td>
									<td class="r mono">{num(p.sessions)}</td>
									<td class="r mono">{num(p.orders)}</td>
									<td class="r mono">{aud(p.revenue_aud)}</td>
									<td class="r mono">{pct(p.conversion_pct)}</td>
								</tr>
							{:else}
								<tr><td colspan="5" class="a-empty">No platforms yet. <a href="/admin/agents/platforms">Add One</a></td></tr>
							{/each}
						</tbody>
					</table>
				</div>
			</section>
		</div>

		<div class="two">
			<section class="a-card">
				<h2>Open Checkout By Agent · Tier 1</h2>
				<div class="scroll">
					<table class="a-table">
						<thead><tr><th>Agent</th><th class="r">Links</th><th class="r">Failed</th><th class="r">Paid</th><th class="r">Revenue</th><th class="r">Link → Paid</th></tr></thead>
						<tbody>
							{#each d.agents as a (a.agent)}
								<tr>
									<td class="cap">{a.agent}</td>
									<td class="r mono">{num(a.links)}</td>
									<td class="r mono" class:failc={a.failed > 0}>{num(a.failed)}</td>
									<td class="r mono">{num(a.paid)}</td>
									<td class="r mono">{aud(a.revenue_aud)}</td>
									<td class="r mono">{pct(a.conversion_pct)}</td>
								</tr>
							{:else}
								<tr><td colspan="6" class="a-empty">No checkout links in this period.</td></tr>
							{/each}
						</tbody>
					</table>
				</div>
			</section>

			<section class="a-card">
				<h2>Top Agent-Bought Products</h2>
				<div class="scroll">
					<table class="a-table">
						<thead><tr><th>Product</th><th class="r">Units</th><th class="r">Revenue</th></tr></thead>
						<tbody>
							{#each d.top_products as p (p.title)}
								<tr>
									<td>{#if p.slug}<a href="/products/{p.slug}" target="_blank" rel="noopener">{p.title}</a>{:else}{p.title}{/if}</td>
									<td class="r mono">{num(p.units)}</td>
									<td class="r mono">{aud(p.revenue_aud)}</td>
								</tr>
							{:else}
								<tr><td colspan="3" class="a-empty">No agent orders in this period.</td></tr>
							{/each}
						</tbody>
					</table>
				</div>
			</section>
		</div>

		<section class="a-card block">
			<h2>Agent Traffic<Info term="agent_traffic" /></h2>
			<ul class="bars">
				{#each d.traffic as t (t.agent)}
					<li>
						<span class="bn cap">{t.agent}</span>
						<span class="bar"><span style="width:{(t.hits / maxHits) * 100}%"></span></span>
						<span class="bv mono">{num(t.hits)}</span>
						<span class="be">{topEndpoints(t.endpoints)}</span>
					</li>
				{:else}
					<li class="a-empty">No agent requests recorded in this period.</li>
				{/each}
			</ul>
		</section>

		<section class="a-card" id="problems">
			<h2>Failed & Abandoned Checkouts</h2>
			<div class="scroll">
				<table class="a-table">
					<thead><tr><th>When</th><th>Kind</th><th>Tier</th><th>Agent / Platform</th><th>Reason</th><th class="r">Value</th><th>Reference</th></tr></thead>
					<tbody>
						{#each d.problems as p, i (i)}
							<tr>
								<td class="mono nowrap">{dt(p.at)}</td>
								<td><span class="pill" class:fail={p.kind === 'failed'}>{p.kind === 'failed' ? 'Failed' : 'Abandoned'}</span></td>
								<td class="mono">{p.tier}</td>
								<td class="cap">{p.who ?? '—'}</td>
								<td>{CODES[p.code] ?? p.code.replace(/_/g, ' ')}</td>
								<td class="r mono">{p.total_aud == null ? '—' : aud(p.total_aud)}</td>
								<td class="mono ref">{p.ref ?? '—'}</td>
							</tr>
						{:else}
							<tr><td colspan="7" class="a-empty">Nothing failed or abandoned in this period.</td></tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>
	{:else if !err}
		<div class="skel" aria-hidden="true"></div>
	{/if}
</div>

<style>
	.seg {
		margin: 0;
	}
	.kpis.dim {
		opacity: 0.6;
		transition: opacity var(--dur-fast) var(--ease);
	}
	.chart {
		margin-bottom: 20px;
	}
	.chart-head {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
	}
	.chart-head h2 {
		font-size: 14px;
		font-family: var(--font-body);
		font-weight: 400;
		letter-spacing: 0.08em;
		color: var(--grey-2);
	}
	.legend {
		display: flex;
		gap: 16px;
		flex-wrap: wrap;
		margin: 0;
		font-size: 12px;
		color: var(--grey-2);
	}
	.sw {
		display: inline-block;
		width: 10px;
		height: 10px;
		margin-right: 6px;
		vertical-align: -1px;
	}
	.two {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 20px;
		margin-bottom: 20px;
	}
	.two > .a-card {
		min-width: 0;
	}
	.block {
		margin-bottom: 20px;
	}
	.scroll {
		overflow-x: auto;
	}
	.cap {
		text-transform: capitalize;
	}
	.nowrap {
		white-space: nowrap;
	}
	.ref {
		max-width: 180px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--grey-2);
	}
	.failc {
		color: var(--accent);
	}
	.pill.fail {
		border-color: var(--accent);
		color: var(--accent);
	}
	.bars {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 10px;
	}
	.bars li {
		display: grid;
		grid-template-columns: 120px minmax(0, 1fr) 64px minmax(0, 1.2fr);
		gap: 12px;
		align-items: center;
		font-size: 13px;
	}
	.bar {
		height: 10px;
		background: var(--grey-1);
	}
	.bar > span {
		display: block;
		height: 100%;
		background: var(--ink);
		transition: width var(--dur-slow) var(--ease);
	}
	.bv {
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.be {
		color: var(--grey-2);
		font-size: 12px;
	}
	.skel {
		height: 420px;
		background: var(--grey-1);
	}
	#problems {
		scroll-margin-top: 16px;
	}
	@media (max-width: 1100px) {
		.two {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	@media (max-width: 720px) {
		.kpis > div:last-child:nth-child(odd) {
			grid-column: 1 / -1;
		}
		.bars li {
			grid-template-columns: 90px minmax(0, 1fr) 48px;
		}
		.be {
			grid-column: 1 / -1;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.bar > span,
		.kpis.dim {
			transition: none;
		}
	}
</style>
