<script lang="ts">
	let { before, after }: { before: Record<string, unknown> | null; after: Record<string, unknown> | null } = $props();

	const keys = $derived([...new Set([...Object.keys(before ?? {}), ...Object.keys(after ?? {})])].sort());
	const fmt = (v: unknown) => (v === undefined ? '—' : JSON.stringify(v, null, 1));
	const changed = (k: string) => JSON.stringify(before?.[k]) !== JSON.stringify(after?.[k]);
</script>

{#if keys.length}
	<div class="a-scroll">
		<table class="diff">
			<thead><tr><th>Field</th><th>Before</th><th>After</th></tr></thead>
			<tbody>
				{#each keys as k (k)}
					<tr class:ch={changed(k)}>
						<td class="k">{k}</td>
						<td><pre>{fmt(before?.[k])}</pre></td>
						<td><pre>{fmt(after?.[k])}</pre></td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
{:else}
	<p class="none">No field changes recorded.</p>
{/if}

<style>
	.diff {
		width: 100%;
		border-collapse: collapse;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 12px;
	}
	th {
		text-align: left;
		font-weight: 400;
		color: var(--grey-2);
		font-size: 10px;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		padding: 6px 8px;
	}
	td {
		padding: 6px 8px;
		vertical-align: top;
		border-top: 1px solid var(--grey-3);
	}
	pre {
		margin: 0;
		white-space: pre-wrap;
		word-break: break-word;
		font: inherit;
	}
	tr.ch .k {
		color: var(--accent);
		font-weight: 600;
	}
	tr.ch td:last-child {
		box-shadow: inset 2px 0 0 var(--accent);
	}
	.none {
		font-size: 12px;
		color: var(--grey-2);
		margin: 0;
	}
</style>
