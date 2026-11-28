<script lang="ts">
	let { tabs, value = $bindable() }: { tabs: { id: string; label: string; count?: number | null }[]; value: string } = $props();
</script>

<div class="tabs" role="tablist">
	{#each tabs as t (t.id)}
		<button role="tab" aria-selected={value === t.id} class:on={value === t.id} onclick={() => (value = t.id)}>
			{t.label}{#if t.count != null}<span class="n">{t.count}</span>{/if}
		</button>
	{/each}
</div>

<style>
	.tabs {
		display: flex;
		border-bottom: 1px solid var(--grey-3);
		margin-bottom: 20px;
		overflow-x: auto;
	}
	button {
		border: 0;
		background: none;
		padding: 10px 14px;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--grey-2);
		border-bottom: 2px solid transparent;
		margin-bottom: -1px;
		cursor: pointer;
		white-space: nowrap;
		transition:
			color var(--dur-fast) var(--ease),
			border-color var(--dur-fast) var(--ease);
	}
	button:hover {
		color: var(--ink);
	}
	button.on {
		color: var(--ink);
		border-bottom-color: var(--ink);
	}
	.n {
		margin-left: 6px;
		padding: 1px 5px;
		background: var(--grey-1);
		color: var(--ink);
	}
</style>
