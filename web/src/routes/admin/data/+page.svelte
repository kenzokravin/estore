<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import Info from '$lib/admin/Info.svelte';
	import Icon from '$lib/admin/Icon.svelte';
	import TimeChart, { type ChartSeries } from '$lib/admin/data/TimeChart.svelte';
	import { fmtValue, fmtBucket, fmtDelta } from '$lib/admin/data/format';
	import { PRESETS, range, sydneyToday, fyLabel, type Preset } from '$lib/admin/data/periods';
	import { adm, qs } from '$lib/admin/api';
	import type { Term } from '$lib/admin/glossary';

	let { data } = $props();

	type Unit = 'aud' | 'count';
	type Metric = { key: string; label: string; unit: Unit; ledger?: boolean; term?: Term; inverse?: boolean; splits: string[] };
	const ALL_SPLITS = ['channel', 'collection', 'product', 'customer_type'];
	const METRICS: Metric[] = [
		{ key: 'revenue_gross', label: 'Gross Revenue', unit: 'aud', term: 'revenue_gross', splits: ALL_SPLITS },
		{ key: 'orders', label: 'Orders', unit: 'count', splits: ALL_SPLITS },
		{ key: 'aov', label: 'AOV', unit: 'aud', term: 'aov', splits: ['channel', 'customer_type'] },
		{ key: 'units', label: 'Units', unit: 'count', splits: ALL_SPLITS },
		{ key: 'new_customers', label: 'New Customers', unit: 'count', term: 'new_customers', splits: ['channel', 'customer_type'] },
		{ key: 'returning_customers', label: 'Returning', unit: 'count', term: 'returning_customers', splits: ['channel', 'customer_type'] },
		{ key: 'revenue_net', label: 'Net Revenue', unit: 'aud', ledger: true, term: 'net_revenue', splits: [] },
		{ key: 'gross_profit', label: 'Gross Profit', unit: 'aud', ledger: true, term: 'gross_profit', splits: [] },
		{ key: 'contribution', label: 'Contribution', unit: 'aud', ledger: true, term: 'contribution', splits: [] },
		{ key: 'net_profit', label: 'Net Profit', unit: 'aud', ledger: true, term: 'net_profit', splits: [] },
		{ key: 'refunds', label: 'Refunds', unit: 'aud', ledger: true, term: 'refunds', inverse: true, splits: [] }
	];
	const M = Object.fromEntries(METRICS.map((m) => [m.key, m]));
	const SPLITS: [string, string][] = [
		['', 'None'],
		['channel', 'Channel'],
		['collection', 'Collection'],
		['product', 'Product'],
		['customer_type', 'Customer Type']
	];
	const GRAINS: [string, string][] = [
		['auto', 'Auto'],
		['hour', 'Hour'],
		['day', 'Day'],
		['week', 'Week'],
		['month', 'Month']
	];
	const TYPES = [
		['line', 'Line'],
		['area', 'Area'],
		['bar', 'Bar']
	] as const;
	// Validated categorical order (dataviz validator, light surface): blue, accent, aqua, violet, yellow; Other = grey.
	const SPLIT_COLORS = ['#2a78d6', '#ff4f1f', '#1baf7a', '#4a3aa7', '#eda100'];
	const METRIC_COLORS = ['#0a0a0a', '#ff4f1f'];
	const OTHER = '#8a8a86';

	// ── state ⇄ URL ──
	const sp = page.url.searchParams;
	const initialMetrics = (sp.get('m') ?? 'revenue_gross,orders').split(',').filter((k) => M[k]).slice(0, 2);
	let metrics = $state<string[]>(initialMetrics.length ? initialMetrics : ['revenue_gross']);
	let preset = $state<Preset>((PRESETS.map((p) => p[0]) as string[]).includes(sp.get('p') ?? '') ? (sp.get('p') as Preset) : '30d');
	const today = sydneyToday();
	let from = $state(sp.get('from') ?? range('30d', today)[0]!);
	let to = $state(sp.get('to') ?? today);
	let grain = $state(sp.get('g') ?? 'auto');
	let compare = $state(sp.get('c') ?? 'prev');
	let split = $state(sp.get('s') ?? '');
	let type = $state<'line' | 'area' | 'bar'>((['line', 'area', 'bar'] as const).find((t) => t === sp.get('t')) ?? 'line');
	let hidden = $state<string[]>([]);

	const splitOk = (s: string) => !s || metrics.every((k) => M[k].splits.includes(s));
	const [qFrom, qTo] = $derived(preset === 'custom' ? [from, to] : range(preset, today));

	$effect(() => {
		const u = new URL(page.url);
		const set = (k: string, v: string | null) => (v ? u.searchParams.set(k, v) : u.searchParams.delete(k));
		set('m', metrics.join(','));
		set('p', preset);
		set('from', preset === 'custom' ? from : null);
		set('to', preset === 'custom' ? to : null);
		set('g', grain === 'auto' ? null : grain);
		set('c', compare);
		set('s', split || null);
		set('t', type === 'line' ? null : type);
		if (u.search !== page.url.search) goto(u, { replaceState: true, keepFocus: true, noScroll: true });
	});

	function toggleMetric(k: string) {
		hidden = [];
		if (metrics.includes(k)) {
			if (metrics.length > 1) metrics = metrics.filter((x) => x !== k);
			return;
		}
		// With a split, one metric at a time; otherwise up to two (the newest replaces the second).
		metrics = split ? [k] : metrics.length < 2 ? [...metrics, k] : [metrics[0], k];
		if (!splitOk(split)) split = '';
	}
	function setSplit(s: string) {
		hidden = [];
		split = s;
		if (s && metrics.length > 1) metrics = [metrics[0]];
	}

	// ── fetch ──
	type Point = { t: string; v: number };
	type S = { metric: string; unit: Unit; split: string | null; points: Point[]; total?: number | null };
	type Resp = {
		grain: string;
		from: string;
		to: string;
		earliest: string | null;
		series: S[];
		compare: null | { kind: string; from: string; to: string; series: S[] };
		totals: Record<string, { value: number; compare: number | null; delta_pct: number | null; unit: Unit }>;
	};
	let res = $state<Resp | null>(null);
	let err = $state<string | null>(null);
	let loading = $state(false);
	let seq = 0;

	$effect(() => {
		const q = qs({ metrics: metrics.join(','), from: qFrom, to: qTo, grain, compare: compare === 'none' ? null : compare, split: split || null });
		const mine = ++seq;
		loading = true;
		adm
			.get<Resp>(`/data/timeseries${q}`)
			.then((r) => {
				if (mine !== seq) return;
				res = r;
				err = null;
			})
			.catch((e) => {
				if (mine === seq) err = (e as Error).message;
			})
			.finally(() => {
				if (mine === seq) loading = false;
			});
	});

	// ── series for the chart ──
	const units = $derived([...new Set(metrics.map((k) => M[k].unit))]);
	// Two metrics in different units get their own y-axes; same unit shares one scale (honest comparison).
	const axisOf = (k: string): 0 | 1 => (units.length > 1 && M[k].unit === units[1] ? 1 : 0);
	const sid = (s: S) => `${s.metric}|${s.split ?? ''}`;
	const labelOf = (s: S) => (s.split ? s.split : M[s.metric]?.label ?? s.metric);
	const all = $derived.by((): ChartSeries[] => {
		if (!res) return [];
		const out: ChartSeries[] = [];
		const keys = res.series.filter((s) => s.split).map((s) => s.split!);
		const colorFor = (s: S) => (s.split ? (s.split === 'Other' ? OTHER : SPLIT_COLORS[keys.indexOf(s.split) % SPLIT_COLORS.length]) : METRIC_COLORS[metrics.indexOf(s.metric)] ?? '#0a0a0a');
		for (const s of res.series) {
			out.push({ id: sid(s), label: labelOf(s), color: colorFor(s), unit: s.unit, axis: axisOf(s.metric), values: s.points.map((p) => p.v) });
		}
		for (const s of res.compare?.series ?? []) {
			out.push({ id: `cmp:${sid(s)}`, of: sid(s), label: `${labelOf(s)} (${res.compare!.kind === 'yoy' ? 'Last Year' : 'Previous'})`, color: colorFor(s), unit: s.unit, axis: axisOf(s.metric), values: s.points.map((p) => p.v), dashed: true });
		}
		return out;
	});
	const shown = $derived(all.filter((s) => !hidden.includes(s.of ?? s.id)));
	const labels = $derived(res?.series[0]?.points.map((p) => p.t) ?? []);
	const cmpLabels = $derived(res?.compare?.series[0]?.points.map((p) => p.t) ?? []);
	const legend = $derived(all.filter((s) => !s.dashed));
	const toggle = (id: string) => (hidden = hidden.includes(id) ? hidden.filter((h) => h !== id) : [...hidden, id]);

	const title = $derived(metrics.map((k) => M[k].label).join(' & ') + (split ? ` by ${SPLITS.find((s) => s[0] === split)?.[1]}` : ''));
	const periodText = $derived(res ? `${fmtBucket(res.from + 'T00:00:00', 'day', true)} – ${fmtBucket(res.to + 'T00:00:00', 'day', true)}` : '');
	const cmpText = $derived(res?.compare ? `${fmtBucket(res.compare.from + 'T00:00:00', 'day', true)} – ${fmtBucket(res.compare.to + 'T00:00:00', 'day', true)}` : '');

	// ── exports ──
	let chart = $state<ReturnType<typeof TimeChart> | null>(null);
	const fileBase = $derived(`southstar-${metrics.join('-')}${split ? `-by-${split}` : ''}-${res?.from ?? ''}-${res?.to ?? ''}`);
	function csv() {
		if (!res) return;
		const cols = all;
		const head = ['period', ...(cmpLabels.length ? ['compare_period'] : []), ...cols.map((c) => c.label)];
		const rows = labels.map((t, i) => [t, ...(cmpLabels.length ? [cmpLabels[i] ?? ''] : []), ...cols.map((c) => (c.unit === 'aud' ? ((c.values[i] ?? 0) / 100).toFixed(2) : String(c.values[i] ?? 0)))]);
		const cell = (s: string) => `"${s.replace(/"/g, '""')}"`;
		const body = [head, ...rows].map((r) => r.map(cell).join(',')).join('\n');
		const a = document.createElement('a');
		a.href = URL.createObjectURL(new Blob([body], { type: 'text/csv;charset=utf-8' }));
		a.download = `${fileBase}.csv`;
		a.click();
		setTimeout(() => URL.revokeObjectURL(a.href), 1000);
	}
	const png = () => chart?.toPNG(`${fileBase}.png`, shown.map((s) => ({ label: s.label, color: s.color, dashed: s.dashed })));
	let tableOpen = $state(false);
</script>

<div class="a-page wide">
	<header class="a-head">
		<div>
			<p class="label">Overview</p>
			<h1>Data</h1>
		</div>
		<div class="actions">
			<button class="btn ghost a-btn" onclick={csv} disabled={!res}><Icon name="download" size={14} />&nbsp;CSV</button>
			<button class="btn ghost a-btn" onclick={png} disabled={!res}><Icon name="image" size={14} />&nbsp;PNG</button>
		</div>
	</header>

	<!-- controls: one row of filters above the chart -->
	<section class="controls" aria-label="Chart controls">
		<div class="ctl">
			<p class="label">Metrics <span class="hint">up to 2</span></p>
			<div class="metric-chips" role="group" aria-label="Metrics">
				{#each METRICS as m (m.key)}
					{@const on = metrics.includes(m.key)}
					<button class="mchip" class:on aria-pressed={on} onclick={() => toggleMetric(m.key)} title={split && !m.splits.includes(split) ? `Can't split ${m.label} by ${split.replace('_', ' ')}` : ''}>
						{#if on}<span class="sw" style="background:{split ? '#0a0a0a' : METRIC_COLORS[metrics.indexOf(m.key)]}"></span>{/if}
						{m.label}{#if m.ledger}<span class="lg" title="From the ledger">L</span>{/if}
					</button>
				{/each}
			</div>
		</div>
		<div class="ctl">
			<p class="label">Period</p>
			<div class="seg" role="group" aria-label="Period">
				{#each PRESETS as [k, l] (k)}
					<button class:on={preset === k} aria-pressed={preset === k} onclick={() => (preset = k)}>{k === 'fy' ? fyLabel(today) : l}</button>
				{/each}
			</div>
			{#if preset === 'custom'}
				<div class="custom">
					<label class="field"><span>From</span><input type="date" bind:value={from} max={to} /></label>
					<label class="field"><span>To</span><input type="date" bind:value={to} min={from} max={today} /></label>
				</div>
			{/if}
		</div>
		<div class="row3">
			<label class="field sel"><span>Grain<Info term="grain" /></span>
				<select bind:value={grain}>{#each GRAINS as [k, l] (k)}<option value={k}>{l}{k === 'auto' && res && grain === 'auto' ? ` (${res.grain})` : ''}</option>{/each}</select>
			</label>
			<label class="field sel"><span>Compare<Info term="compare_period" /></span>
				<select bind:value={compare}><option value="none">Off</option><option value="prev">Previous Period</option><option value="yoy">Same Period Last Year</option></select>
			</label>
			<label class="field sel"><span>Split By<Info term="split_by" /></span>
				<select value={split} onchange={(e) => setSplit(e.currentTarget.value)}>
					{#each SPLITS as [k, l] (k)}<option value={k} disabled={!!k && !metrics.every((m) => M[m].splits.includes(k))}>{l}</option>{/each}
				</select>
			</label>
			<div class="field sel">
				<span>Chart</span>
				<div class="seg small" role="group" aria-label="Chart type">
					{#each TYPES as [k, l] (k)}<button class:on={type === k} aria-pressed={type === k} onclick={() => (type = k)}>{l}</button>{/each}
				</div>
			</div>
		</div>
	</section>

	{#if err}<p class="notice err" role="alert">{err}</p>{/if}

	<!-- totals strip -->
	{#if res}
		<div class="totals" style="--n:{metrics.length}">
			{#each metrics as k, i (k)}
				{@const t = res.totals[k]}
				{@const good = t?.delta_pct == null ? null : M[k].inverse ? t.delta_pct < 0 : t.delta_pct > 0}
				<div class="tot">
					<p class="label">{#if !split}<span class="sw" style="background:{METRIC_COLORS[i]}"></span>{/if}{M[k].label}{#if M[k].term}<Info term={M[k].term} />{/if}</p>
					<p class="tv">{t ? fmtValue(t.value, t.unit) : '—'}</p>
					{#if res.compare}
						<p class="td">
							<span class:up={good === true} class:down={good === false}>{fmtDelta(t?.delta_pct)}</span>
							<span class="muted">vs {t?.compare == null ? '—' : fmtValue(t.compare, t.unit)}</span>
						</p>
					{/if}
				</div>
			{/each}
			<div class="tot period">
				<p class="label">Period</p>
				<p class="pv">{periodText}</p>
				{#if res.compare}<p class="td muted">vs {cmpText}</p>{/if}
				<p class="td muted">Sydney time · {res.grain}ly</p>
			</div>
		</div>
	{/if}

	<section class="chart-card" aria-busy={loading}>
		<div class="chart-head">
			<h2>{title}</h2>
			<div class="legend" role="group" aria-label="Series — click to show or hide">
				{#each legend as s (s.id)}
					{@const off = hidden.includes(s.id)}
					<button class="lg-item" class:off aria-pressed={!off} onclick={() => toggle(s.id)}>
						<span class="ln" style="background:{s.color}"></span>{s.label}
						{#if split}<span class="lv">{fmtValue(res?.series.find((x) => sid(x) === s.id)?.total ?? 0, s.unit)}</span>{/if}
					</button>
				{/each}
				{#if res?.compare}<span class="lg-note"><span class="ln dash" style="--c:#8a8a86"></span>{res.compare.kind === 'yoy' ? 'Last Year' : 'Previous Period'}</span>{/if}
			</div>
		</div>
		{#if units.length > 1 && !split}
			<p class="axes"><span><span class="sw" style="background:{METRIC_COLORS[0]}"></span>Left: {M[metrics[0]].label}</span><span>Right: {M[metrics[1]].label}<span class="sw" style="background:{METRIC_COLORS[1]}"></span></span></p>
		{/if}
		{#if res && labels.length}
			<div class="plot" class:loading>
				<TimeChart bind:this={chart} series={shown} {labels} compareLabels={cmpLabels} grain={res.grain} {type} {title} />
			</div>
		{:else if loading}
			<div class="placeholder" aria-hidden="true"></div>
		{:else if res}
			<p class="a-empty">No data in this period.</p>
		{/if}

		<details class="tbl" bind:open={tableOpen}>
			<summary>Data Table</summary>
			{#if tableOpen && res}
				<div class="scroll">
					<table class="a-table">
						<thead>
							<tr>
								<th>Period</th>
								{#each all as c (c.id)}<th class="r">{c.label}</th>{/each}
							</tr>
						</thead>
						<tbody>
							{#each labels as t, i (t)}
								<tr>
									<td class="mono">{fmtBucket(t, res.grain, true)}{#if cmpLabels[i]}<br /><span class="muted">vs {fmtBucket(cmpLabels[i], res.grain, true)}</span>{/if}</td>
									{#each all as c (c.id)}<td class="r mono" class:muted={c.dashed}>{fmtValue(c.values[i] ?? 0, c.unit)}</td>{/each}
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
		</details>
	</section>
	<p class="foot">Orders, revenue, units and customers come from paid orders; Net Revenue, profit and refunds come from the ledger (same lines as Finance → P&amp;L). Buckets are Australia/Sydney time.</p>
</div>

<style>
	.controls {
		display: grid;
		gap: 16px;
		padding: 16px 18px;
		border: 1px solid var(--grey-3);
		margin-bottom: 16px;
	}
	.ctl p,
	.tot p {
		margin: 0;
	}
	.ctl .label {
		margin-bottom: 8px;
	}
	.hint {
		color: var(--grey-2);
		font-weight: 400;
		letter-spacing: 0.04em;
		text-transform: none;
		margin-left: 6px;
	}
	.metric-chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.mchip {
		display: inline-flex;
		align-items: center;
		gap: 7px;
		height: 30px;
		padding: 0 12px;
		border: 1px solid var(--grey-3);
		background: var(--white);
		font-family: var(--font-body);
		font-size: 12px;
		cursor: pointer;
		transition:
			border-color var(--dur-fast) var(--ease),
			background var(--dur-fast) var(--ease);
	}
	.mchip:hover {
		border-color: var(--ink);
	}
	.mchip.on {
		border-color: var(--ink);
		background: var(--grey-1);
		font-weight: 600;
	}
	.lg {
		font-size: 9px;
		font-weight: 600;
		color: var(--grey-2);
		border: 1px solid var(--grey-3);
		padding: 0 3px;
	}
	.sw {
		display: inline-block;
		width: 9px;
		height: 9px;
		margin-right: 6px;
		flex: none;
	}
	.seg {
		display: inline-flex;
		flex-wrap: wrap;
		border: 1px solid var(--grey-3);
	}
	.seg button {
		height: 32px;
		padding: 0 12px;
		border: 0;
		border-right: 1px solid var(--grey-3);
		background: var(--white);
		font-family: var(--font-body);
		font-size: 11px;
		font-weight: 500;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		font-variant-numeric: tabular-nums;
		cursor: pointer;
		transition: background var(--dur-fast) var(--ease);
	}
	.seg button:last-child {
		border-right: 0;
	}
	.seg button:hover {
		background: var(--grey-1);
	}
	.seg button.on {
		background: var(--ink);
		color: var(--white);
	}
	.seg.small button {
		height: 36px;
	}
	.custom {
		display: flex;
		gap: 10px;
		margin-top: 10px;
	}
	.custom input {
		height: 36px;
		font-size: 13px;
	}
	.row3 {
		display: flex;
		flex-wrap: wrap;
		gap: 12px;
		align-items: end;
	}
	.sel {
		min-width: 150px;
	}
	.sel select {
		height: 36px;
		font-size: 13px;
	}
	.totals {
		display: grid;
		grid-template-columns: repeat(var(--n), minmax(0, 1fr)) minmax(0, 1.2fr);
		gap: 1px;
		background: var(--grey-3);
		border: 1px solid var(--grey-3);
		margin-bottom: 16px;
	}
	.tot {
		background: var(--white);
		padding: 14px 18px;
		display: grid;
		gap: 4px;
		align-content: start;
	}
	.tot .label {
		display: flex;
		align-items: center;
	}
	.tv {
		font-family: var(--font-head);
		font-weight: 600;
		font-size: 28px;
		letter-spacing: -0.01em;
		font-variant-numeric: tabular-nums;
	}
	.pv {
		font-size: 14px;
		font-weight: 500;
	}
	.td {
		font-size: 12px;
		font-variant-numeric: tabular-nums;
		display: flex;
		gap: 8px;
	}
	.muted {
		color: var(--grey-2);
	}
	.chart-card {
		border: 1px solid var(--grey-3);
		padding: 16px 18px 8px;
	}
	.chart-head {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 16px;
		flex-wrap: wrap;
		margin-bottom: 8px;
	}
	.chart-head h2 {
		font-size: 16px;
	}
	.legend {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 14px;
		align-items: center;
	}
	.lg-item {
		display: inline-flex;
		align-items: center;
		gap: 7px;
		border: 0;
		background: none;
		padding: 4px 0;
		font-family: var(--font-body);
		font-size: 12px;
		cursor: pointer;
		color: var(--ink);
		transition: opacity var(--dur-fast) var(--ease);
	}
	.lg-item.off {
		opacity: 0.35;
		text-decoration: line-through;
	}
	.lv {
		color: var(--grey-2);
		font-variant-numeric: tabular-nums;
	}
	.ln {
		display: inline-block;
		width: 16px;
		height: 2px;
	}
	.ln.dash {
		background: repeating-linear-gradient(90deg, var(--c) 0 4px, transparent 4px 7px);
		opacity: 0.7;
	}
	.lg-note {
		display: inline-flex;
		align-items: center;
		gap: 7px;
		font-size: 12px;
		color: var(--grey-2);
	}
	.axes {
		display: flex;
		justify-content: space-between;
		margin: 0 0 4px;
		font-size: 10px;
		font-weight: 600;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--grey-2);
	}
	.axes > span {
		display: inline-flex;
		align-items: center;
	}
	.axes > span:last-child .sw {
		margin: 0 0 0 6px;
	}
	.plot {
		transition: opacity var(--dur) var(--ease);
	}
	.plot.loading {
		opacity: 0.5;
	}
	.placeholder {
		height: 340px;
		background: linear-gradient(var(--grey-1), var(--grey-1)) no-repeat center / 100% 1px;
	}
	.tbl {
		border-top: 1px solid var(--grey-3);
		margin-top: 8px;
		padding: 10px 0 6px;
	}
	.tbl summary {
		cursor: pointer;
		font-size: 11px;
		font-weight: 600;
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}
	.scroll {
		overflow-x: auto;
		max-height: 420px;
		margin-top: 10px;
	}
	.foot {
		margin-top: 14px;
		font-size: 12px;
		color: var(--grey-2);
	}
	@media (max-width: 900px) {
		.totals {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.tot.period {
			grid-column: 1 / -1;
		}
	}
	@media (max-width: 560px) {
		.controls,
		.chart-card {
			padding-left: 12px;
			padding-right: 12px;
		}
		.sel {
			min-width: calc(50% - 6px);
			flex: 1;
		}
		.tv {
			font-size: 22px;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.plot {
			transition: none;
		}
	}
</style>
