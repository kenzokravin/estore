<script lang="ts">
	import type { SizeChart } from '$lib/types';

	let { chart, caption }: { chart: SizeChart; caption?: string } = $props();

	let unit = $state<'cm' | 'in'>('cm');
	$effect.pre(() => {
		unit = chart.unit;
	});

	const NUMERIC = /^[\d.\s–\-/]+$/;
	const lengthCols = $derived(
		new Set(
			chart.length_columns ??
				chart.columns.map((_, i) => i).filter((i) => i > 0 && chart.rows.every((r) => NUMERIC.test(r[i] ?? '')))
		)
	);

	function convert(cell: string): string {
		if (unit === chart.unit) return cell;
		return cell.replace(/\d+(?:\.\d+)?/g, (m) => {
			const v = Number(m);
			return unit === 'in' ? (Math.round((v / 2.54) * 10) / 10).toString() : Math.round(v * 2.54).toString();
		});
	}
</script>

<div class="chart">
	<div class="units" role="group" aria-label="Measurement Units">
		<button type="button" aria-pressed={unit === 'cm'} onclick={() => (unit = 'cm')}>CM</button>
		<button type="button" aria-pressed={unit === 'in'} onclick={() => (unit = 'in')}>IN</button>
	</div>
	<div class="scroll">
		<table>
			{#if caption}<caption class="visually-hidden">{caption}</caption>{/if}
			<thead>
				<tr>
					{#each chart.columns as c, i (i)}
						<th scope="col">{c}{#if lengthCols.has(i)}<span class="u">&nbsp;({unit})</span>{/if}</th>
					{/each}
				</tr>
			</thead>
			<tbody>
				{#each chart.rows as row, r (r)}
					<tr>
						{#each row as cell, i (i)}
							{#if i === 0}<th scope="row">{cell}</th>{:else}<td>{lengthCols.has(i) ? convert(cell) : cell}</td>{/if}
						{/each}
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
</div>

<style>
	.chart {
		display: grid;
		gap: 14px;
	}
	.units {
		display: inline-flex;
		justify-self: start;
		border: var(--rule-ink);
	}
	.units button {
		height: 30px;
		min-width: 48px;
		padding: 0 12px;
		border: 0;
		background: var(--white);
		color: var(--ink);
		cursor: pointer;
		font-family: var(--font-body);
		font-size: 11px;
		font-weight: 600;
		letter-spacing: 0.1em;
		transition:
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	.units button[aria-pressed='true'] {
		background: var(--ink);
		color: var(--white);
	}
	.scroll {
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-variant-numeric: tabular-nums;
		font-size: 14px;
	}
	th,
	td {
		text-align: left;
		padding: 11px 12px 11px 0;
		border-bottom: var(--rule);
		white-space: nowrap;
	}
	thead th {
		font-size: 11px;
		font-weight: 500;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--grey-2);
		border-bottom: var(--rule-ink);
	}
	.u {
		text-transform: none;
		letter-spacing: 0;
	}
	tbody th {
		font-weight: 600;
	}
</style>
