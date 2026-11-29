<script lang="ts" module>
	export type ChartSeries = {
		id: string;
		label: string;
		color: string;
		unit: 'aud' | 'count';
		axis: 0 | 1;
		values: number[]; // aligned with `labels`
		dashed?: boolean; // compare period
		of?: string; // compare: id of the series it shadows
	};
</script>

<script lang="ts">
	import { fmtValue, fmtAxis, fmtBucket } from './format';

	let {
		series,
		labels,
		compareLabels = [],
		grain,
		type = 'line',
		height = 340,
		title = 'Chart'
	}: {
		series: ChartSeries[];
		labels: string[];
		compareLabels?: string[];
		grain: string;
		type?: 'line' | 'area' | 'bar';
		height?: number;
		title?: string;
	} = $props();

	let width = $state(800);
	let svgEl = $state<SVGSVGElement | null>(null);
	let wrap = $state<HTMLDivElement | null>(null);
	let hover = $state<number | null>(null);
	let focused = $state(false);

	const n = $derived(labels.length);
	const axes = $derived(([0, 1] as const).filter((a) => series.some((s) => s.axis === a)));
	const narrow = $derived(width < 520);
	const pad = $derived({ t: 16, r: axes.includes(1) ? (narrow ? 40 : 64) : 16, b: 34, l: narrow ? 44 : 64 });
	const iw = $derived(Math.max(10, width - pad.l - pad.r));
	const ih = $derived(Math.max(10, height - pad.t - pad.b));

	/** Nice scale: ~5 ticks covering [min(0, lo), hi]. */
	function nice(lo: number, hi: number) {
		if (hi === lo) hi = lo + 1;
		const span = hi - lo;
		const raw = span / 4;
		const mag = Math.pow(10, Math.floor(Math.log10(raw)));
		const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? 10 * mag;
		const min = Math.floor(lo / step) * step;
		const max = Math.ceil(hi / step) * step;
		const ticks: number[] = [];
		for (let v = min; v <= max + step / 2; v += step) ticks.push(Math.round(v * 1e6) / 1e6);
		return { min, max, ticks };
	}
	const scales = $derived(
		([0, 1] as const).map((a) => {
			const vals = series.filter((s) => s.axis === a).flatMap((s) => s.values);
			if (!vals.length) return null;
			const lo = Math.min(0, ...vals);
			const hi = Math.max(0, ...vals);
			const unit = series.find((s) => s.axis === a)?.unit ?? 'count';
			// Counts: integer steps.
			const sc = nice(lo, unit === 'count' ? Math.max(hi, 4) : hi);
			return { ...sc, unit };
		})
	);
	const y = (a: 0 | 1, v: number) => {
		const s = scales[a]!;
		return pad.t + ih - ((v - s.min) / (s.max - s.min || 1)) * ih;
	};
	const band = $derived(iw / Math.max(1, n));
	const x = (i: number) => (type === 'bar' ? pad.l + band * i + band / 2 : pad.l + (n <= 1 ? iw / 2 : (iw * i) / (n - 1)));

	const xTicks = $derived.by(() => {
		const want = Math.max(3, Math.floor(iw / (narrow ? 70 : 96)));
		const every = Math.max(1, Math.ceil(n / want));
		const out: number[] = [];
		for (let i = 0; i < n; i += every) out.push(i);
		return out;
	});

	function linePath(vals: number[], a: 0 | 1) {
		return vals.map((v, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(a, v).toFixed(1)}`).join('');
	}
	function areaPath(vals: number[], a: 0 | 1) {
		if (!vals.length) return '';
		const base = y(a, Math.max(scales[a]!.min, 0));
		return `${linePath(vals, a)}L${x(vals.length - 1).toFixed(1)},${base.toFixed(1)}L${x(0).toFixed(1)},${base.toFixed(1)}Z`;
	}
	const solid = $derived(series.filter((s) => !s.dashed));
	const dashed = $derived(series.filter((s) => s.dashed));
	const barW = $derived(Math.max(1, Math.min(28, (band * 0.72) / Math.max(1, solid.length)) - (solid.length > 1 ? 2 : 0)));

	// ── hover / keyboard ──
	function idxAt(clientX: number) {
		const r = svgEl!.getBoundingClientRect();
		const px = ((clientX - r.left) / r.width) * width;
		const i = type === 'bar' ? Math.floor((px - pad.l) / band) : Math.round(((px - pad.l) / iw) * (n - 1));
		return Math.max(0, Math.min(n - 1, i));
	}
	function onMove(e: PointerEvent) {
		if (n) hover = idxAt(e.clientX);
	}
	function onKey(e: KeyboardEvent) {
		if (!n) return;
		const cur = hover ?? (e.key === 'ArrowLeft' || e.key === 'End' ? n : -1);
		const next = { ArrowRight: cur + 1, ArrowLeft: cur - 1, Home: 0, End: n - 1, PageUp: cur - 7, PageDown: cur + 7 }[e.key];
		if (next !== undefined) {
			e.preventDefault();
			hover = Math.max(0, Math.min(n - 1, next));
		} else if (e.key === 'Escape') hover = null;
	}

	const tipLeft = $derived(hover === null ? 0 : x(hover));
	const tipFlip = $derived(hover !== null && tipLeft > width * 0.62);
	const announce = $derived(
		hover === null
			? ''
			: `${fmtBucket(labels[hover], grain, true)}: ` + solid.map((s) => `${s.label} ${fmtValue(s.values[hover!] ?? 0, s.unit)}`).join(', ')
	);

	function delta(cur: number, prev: number | undefined) {
		if (prev === undefined || prev === 0) return null;
		return ((cur - prev) / Math.abs(prev)) * 100;
	}

	/** PNG via canvas from the live SVG (fonts/colours are attributes, so the clone renders standalone). */
	export async function toPNG(filename: string, legend: { label: string; color: string; dashed?: boolean }[]) {
		if (!svgEl) return;
		const scale = 2;
		const headH = 56;
		const clone = svgEl.cloneNode(true) as SVGSVGElement;
		clone.querySelectorAll('[data-noexport]').forEach((n) => n.remove());
		clone.setAttribute('xmlns', 'http://www.w3.org/2000/svg');
		clone.setAttribute('width', String(width));
		clone.setAttribute('height', String(height));
		const xml = new XMLSerializer().serializeToString(clone);
		const url = URL.createObjectURL(new Blob([xml], { type: 'image/svg+xml;charset=utf-8' }));
		try {
			const img = new Image();
			await new Promise<void>((res, rej) => {
				img.onload = () => res();
				img.onerror = () => rej(new Error('Could not render chart'));
				img.src = url;
			});
			const c = document.createElement('canvas');
			c.width = width * scale;
			c.height = (height + headH) * scale;
			const ctx = c.getContext('2d')!;
			ctx.scale(scale, scale);
			ctx.fillStyle = '#ffffff';
			ctx.fillRect(0, 0, width, height + headH);
			const font = getComputedStyle(document.body).fontFamily;
			ctx.fillStyle = '#0a0a0a';
			ctx.font = `600 15px ${font}`;
			ctx.fillText(title.toUpperCase(), pad.l, 24);
			let lx = pad.l;
			ctx.font = `500 11px ${font}`;
			for (const l of legend) {
				ctx.strokeStyle = l.color;
				ctx.lineWidth = 2;
				ctx.setLineDash(l.dashed ? [4, 3] : []);
				ctx.beginPath();
				ctx.moveTo(lx, 41);
				ctx.lineTo(lx + 16, 41);
				ctx.stroke();
				ctx.fillStyle = '#52514e';
				ctx.fillText(l.label, lx + 22, 45);
				lx += 22 + ctx.measureText(l.label).width + 18;
			}
			ctx.drawImage(img, 0, headH, width, height);
			const blob = await new Promise<Blob | null>((r) => c.toBlob(r, 'image/png'));
			if (!blob) return;
			const a = document.createElement('a');
			a.href = URL.createObjectURL(blob);
			a.download = filename;
			a.click();
			setTimeout(() => URL.revokeObjectURL(a.href), 1000);
		} finally {
			URL.revokeObjectURL(url);
		}
	}
</script>

<div class="chart" bind:this={wrap} bind:clientWidth={width} style="height:{height}px">
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
	<svg
		bind:this={svgEl}
		{width}
		{height}
		viewBox="0 0 {width} {height}"
		role="application"
		aria-roledescription="chart"
		aria-label="{title}. Use left and right arrow keys to step through {n} points."
		tabindex="0"
		onpointermove={onMove}
		onpointerdown={onMove}
		onpointerleave={(e) => e.pointerType !== 'touch' && !focused && (hover = null)}
		onfocus={() => (focused = svgEl?.matches(':focus-visible') ?? true)}
		onblur={() => ((focused = false), (hover = null))}
		onkeydown={onKey}
		font-family="Poppins, system-ui, sans-serif"
	>
		<rect x="0" y="0" {width} {height} fill="#ffffff" />
		<!-- grid + y axes -->
		{#each axes as a (a)}
			{@const s = scales[a]!}
			{#each s.ticks as t (t)}
				{#if a === axes[0]}
					<line x1={pad.l} x2={pad.l + iw} y1={y(a, t)} y2={y(a, t)} stroke={t === 0 ? '#b9b9b4' : '#ecece8'} stroke-width="1" shape-rendering="crispEdges" />
				{/if}
				<text
					x={a === 0 ? pad.l - 10 : pad.l + iw + 10}
					y={y(a, t)}
					dy="0.32em"
					text-anchor={a === 0 ? 'end' : 'start'}
					font-size="10.5"
					fill="#8a8a86"
					style="font-variant-numeric: tabular-nums">{fmtAxis(t, s.unit)}</text
				>
			{/each}
		{/each}
		<!-- x ticks -->
		{#each xTicks as i (i)}
			<text x={x(i)} y={pad.t + ih + 20} text-anchor="middle" font-size="10.5" fill="#8a8a86" style="font-variant-numeric: tabular-nums">{fmtBucket(labels[i], grain)}</text>
		{/each}

		<!-- compare (dashed, behind) -->
		{#each dashed as s (s.id)}
			<path d={linePath(s.values, s.axis)} fill="none" stroke={s.color} stroke-width="1.75" stroke-dasharray="5 4" stroke-opacity="0.6" stroke-linejoin="round" stroke-linecap="round" />
		{/each}

		{#if type === 'bar'}
			{#each solid as s, si (s.id)}
				{#each s.values as v, i (i)}
					{@const x0 = x(i) - (solid.length * (barW + 2) - 2) / 2 + si * (barW + 2)}
					{@const y0 = y(s.axis, Math.max(0, v))}
					{@const y1 = y(s.axis, Math.min(0, v))}
					<rect x={x0} y={y0} width={barW} height={Math.max(v === 0 ? 0 : 1, y1 - y0)} fill={s.color} fill-opacity={hover === null || hover === i ? 1 : 0.45} />
				{/each}
			{/each}
		{:else}
			{#each solid as s (s.id)}
				{#if type === 'area'}<path d={areaPath(s.values, s.axis)} fill={s.color} fill-opacity={solid.length > 2 ? 0.06 : 0.1} />{/if}
				<path d={linePath(s.values, s.axis)} fill="none" stroke={s.color} stroke-width="2" stroke-linejoin="round" stroke-linecap="round" />
				{#if n <= 40}
					{#each s.values as v, i (i)}<circle cx={x(i)} cy={y(s.axis, v)} r="2" fill={s.color} />{/each}
				{/if}
			{/each}
		{/if}

		<!-- crosshair -->
		{#if hover !== null}
			<g data-noexport>
				<line x1={x(hover)} x2={x(hover)} y1={pad.t} y2={pad.t + ih} stroke="#0a0a0a" stroke-width="1" stroke-opacity="0.35" shape-rendering="crispEdges" />
				{#if type !== 'bar'}
					{#each series as s (s.id)}
						{#if s.values[hover] !== undefined}
							<circle cx={x(hover)} cy={y(s.axis, s.values[hover])} r={s.dashed ? 3.5 : 4.5} fill={s.dashed ? '#ffffff' : s.color} stroke={s.dashed ? s.color : '#ffffff'} stroke-width="2" />
						{/if}
					{/each}
				{/if}
			</g>
		{/if}
		<rect data-noexport x={pad.l} y={pad.t} width={iw} height={ih} fill="transparent" />
		{#if focused}<rect data-noexport x="1" y="1" width={width - 2} height={height - 2} fill="none" stroke="#ff4f1f" stroke-width="2" />{/if}
	</svg>

	{#if hover !== null}
		<div class="tip" class:flip={tipFlip} class:wide={narrow} style={narrow ? '' : `left:${tipLeft}px`} role="presentation">
			<p class="tt">{fmtBucket(labels[hover], grain, true)}{#if compareLabels[hover]}<span class="vs">vs {fmtBucket(compareLabels[hover], grain, true)}</span>{/if}</p>
			<div class="a-scroll">
				<table>
					<tbody>
						{#each solid as s (s.id)}
							{@const cmp = dashed.find((d) => d.of === s.id)}
							{@const cur = s.values[hover] ?? 0}
							{@const prev = cmp?.values[hover]}
							{@const d = delta(cur, prev)}
							<tr>
								<td><span class="sw" style="background:{s.color}"></span>{s.label}</td>
								<td class="v">{fmtValue(cur, s.unit)}</td>
								{#if cmp}
									<td class="p">{prev === undefined ? '—' : fmtValue(prev, s.unit)}</td>
									<td class="d" class:up={d !== null && d > 0} class:down={d !== null && d < 0}>{d === null ? '' : `${d > 0 ? '+' : ''}${d.toFixed(0)}%`}</td>
								{/if}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</div>
	{/if}
	<p class="sr" aria-live="polite">{announce}</p>
</div>

<style>
	.chart {
		position: relative;
		width: 100%;
		user-select: none;
	}
	svg {
		display: block;
		outline: none;
		touch-action: pan-y;
	}
	.tip {
		position: absolute;
		top: 8px;
		transform: translateX(14px);
		min-width: 180px;
		max-width: 320px;
		padding: 10px 12px;
		background: var(--ink);
		color: var(--white);
		pointer-events: none;
		font-size: 12px;
		z-index: 5;
	}
	.tip.flip {
		transform: translateX(calc(-100% - 14px));
	}
	.tip.wide {
		left: 0;
		right: 0;
		top: 0;
		max-width: none;
		transform: none;
		opacity: 0.96;
	}
	.tt {
		margin: 0 0 6px;
		font-size: 10px;
		font-weight: 600;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--grey-3);
	}
	.vs {
		display: block;
		margin-top: 2px;
		color: var(--grey-2);
	}
	table {
		border-collapse: collapse;
		width: 100%;
	}
	td {
		padding: 2px 0;
		white-space: nowrap;
		font-variant-numeric: tabular-nums;
	}
	td + td {
		padding-left: 12px;
		text-align: right;
	}
	.sw {
		display: inline-block;
		width: 8px;
		height: 8px;
		margin-right: 7px;
		vertical-align: 0;
		outline: 1px solid rgb(255 255 255 / 0.7);
	}
	.v {
		font-weight: 600;
	}
	.p {
		color: var(--grey-2);
	}
	.d.up {
		color: #6fd39a;
	}
	.d.down {
		color: #ff8a6a;
	}
	.sr {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip: rect(0 0 0 0);
	}
</style>
