<script lang="ts">
	// Column chart: one series as ink columns (negatives drop below zero in grey), optional overlay as accent ticks.
	// A visually-hidden table carries the same data for screen readers.
	type Pt = { label: string; value: number; overlay?: number | null };
	let {
		points,
		format,
		title,
		seriesLabel = '',
		overlayLabel = ''
	}: { points: Pt[]; format: (n: number) => string; title: string; seriesLabel?: string; overlayLabel?: string } = $props();

	const H = 160;
	const max = $derived(Math.max(1, ...points.flatMap((p) => [p.value, p.overlay ?? 0])));
	const min = $derived(Math.min(0, ...points.flatMap((p) => [p.value, p.overlay ?? 0])));
	const span = $derived(max - min || 1);
	const y = (v: number) => ((max - v) / span) * H;
	let hover = $state<number | null>(null);
</script>

<figure class="cols">
	<figcaption>
		<span class="label">{title}</span>
		{#if overlayLabel}<span class="key label"><i class="k-bar"></i>{seriesLabel} <i class="k-ov"></i>{overlayLabel}</span>{/if}
	</figcaption>
	<div class="plot" style="--h:{H}px" aria-hidden="true">
		<div class="zero" style="top:{y(0)}px"></div>
		{#each points as p, i (p.label)}
			<div class="col" onmouseenter={() => (hover = i)} onmouseleave={() => (hover = null)} role="presentation">
				<div class="bar" class:neg={p.value < 0} style="top:{y(Math.max(0, p.value))}px;height:{Math.max(1, Math.abs(y(p.value) - y(0)))}px"></div>
				{#if p.overlay != null}<div class="ov" style="top:{y(p.overlay)}px"></div>{/if}
				{#if hover === i}
					<div class="tip mono">{p.label}<br />{format(p.value)}{#if p.overlay != null}<br /><span class="acc">{format(p.overlay)}</span>{/if}</div>
				{/if}
				<span class="x">{p.label.length > 5 ? p.label.slice(5) : p.label}</span>
			</div>
		{/each}
	</div>
	<div class="a-scroll">
		<table class="visually-hidden">
			<caption>{title}</caption>
			<thead><tr><th>Period</th><th>{seriesLabel || 'Value'}</th>{#if overlayLabel}<th>{overlayLabel}</th>{/if}</tr></thead>
			<tbody>
				{#each points as p (p.label)}<tr><td>{p.label}</td><td>{format(p.value)}</td>{#if overlayLabel}<td>{p.overlay != null ? format(p.overlay) : ''}</td>{/if}</tr>{/each}
			</tbody>
		</table>
	</div>
</figure>

<style>
	.cols {
		margin: 0;
	}
	figcaption {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: 14px;
	}
	.key {
		display: inline-flex;
		gap: 6px;
		align-items: center;
	}
	.k-bar,
	.k-ov {
		display: inline-block;
		width: 10px;
		height: 10px;
		background: var(--ink);
		margin-left: 8px;
	}
	.k-ov {
		height: 2px;
		background: var(--accent);
	}
	.plot {
		position: relative;
		height: calc(var(--h) + 22px);
		display: flex;
		gap: 4px;
	}
	.zero {
		position: absolute;
		left: 0;
		right: 0;
		height: 1px;
		background: var(--ink);
	}
	.col {
		position: relative;
		flex: 1;
		height: var(--h);
	}
	.bar {
		position: absolute;
		left: 12%;
		right: 12%;
		background: var(--ink);
		transition: opacity var(--dur-fast) var(--ease);
	}
	.bar.neg {
		background: var(--grey-2);
	}
	.col:hover .bar {
		opacity: 0.7;
	}
	.ov {
		position: absolute;
		left: 0;
		right: 0;
		height: 2px;
		background: var(--accent);
	}
	.x {
		position: absolute;
		bottom: -20px;
		left: 0;
		right: 0;
		text-align: center;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 10px;
		color: var(--grey-2);
	}
	.tip {
		position: absolute;
		bottom: calc(100% + 6px);
		left: 50%;
		translate: -50% 0;
		background: var(--ink);
		color: var(--white);
		padding: 6px 8px;
		font-size: 11px;
		white-space: nowrap;
		z-index: 2;
		pointer-events: none;
	}
	.acc {
		color: var(--accent);
	}
</style>
