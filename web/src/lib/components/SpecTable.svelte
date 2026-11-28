<script lang="ts">
	let { specs }: { specs: { key: string; value: string }[] } = $props();
</script>

{#if specs.length}
	<dl class="specs">
		{#each specs as s, i (i)}
			<div>
				<dt>{s.key}</dt>
				<dd>{s.value}</dd>
			</div>
		{/each}
	</dl>
{/if}

<style>
	.specs {
		margin: 0;
		border-top: var(--rule-ink);
	}
	.specs div {
		display: grid;
		grid-template-columns: minmax(120px, 1fr) 2fr;
		gap: 16px;
		padding: 12px 0;
		border-bottom: var(--rule);
	}
	dt {
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--grey-2);
		padding-top: 2px;
	}
	dd {
		margin: 0;
		font-size: 14px;
	}
</style>
