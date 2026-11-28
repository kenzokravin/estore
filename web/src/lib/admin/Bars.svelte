<script lang="ts">
	// Horizontal bars with value labels. accent=true highlights one row; negatives render grey.
	type Row = { label: string; value: number; accent?: boolean; note?: string };
	let { rows, format }: { rows: Row[]; format: (n: number) => string } = $props();
	const max = $derived(Math.max(1, ...rows.map((r) => Math.abs(r.value))));
</script>

<ul class="bars">
	{#each rows as r (r.label)}
		<li>
			<span class="l">{r.label}</span>
			<span class="track" aria-hidden="true"><span class="fill" class:acc={r.accent} class:neg={r.value < 0} style="width:{(Math.abs(r.value) / max) * 100}%"></span></span>
			<span class="v mono">{format(r.value)}{#if r.note}<em>{r.note}</em>{/if}</span>
		</li>
	{/each}
</ul>

<style>
	.bars {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 8px;
	}
	li {
		display: grid;
		grid-template-columns: minmax(110px, 170px) 1fr minmax(90px, auto);
		gap: 12px;
		align-items: center;
		font-size: 13px;
	}
	.track {
		height: 10px;
		background: var(--grey-1);
	}
	.fill {
		display: block;
		height: 100%;
		background: var(--ink);
	}
	.fill.acc {
		background: var(--accent);
	}
	.fill.neg {
		background: var(--grey-2);
	}
	.v {
		text-align: right;
		font-size: 12px;
	}
	em {
		font-style: normal;
		color: var(--grey-2);
		margin-left: 6px;
	}
</style>
