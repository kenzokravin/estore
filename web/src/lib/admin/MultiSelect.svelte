<script lang="ts">
	import { onDestroy } from 'svelte';
	import { num } from './fmt';

	type Option = { value: string; label?: string; count?: number };
	let {
		options,
		selected = $bindable([]),
		placeholder = 'All',
		label
	}: { options: Option[]; selected?: string[]; placeholder?: string; label: string } = $props();

	let open = $state(false);
	let root = $state<HTMLElement | null>(null);
	const id = `ms-${Math.random().toString(36).slice(2, 8)}`;

	const summary = $derived(
		selected.length === 0
			? placeholder
			: selected.length === 1
				? (options.find((o) => o.value === selected[0])?.label ?? selected[0])
				: `${selected.length} Selected`
	);

	function toggle(v: string) {
		selected = selected.includes(v) ? selected.filter((s) => s !== v) : [...selected, v];
	}
	function onDoc(e: PointerEvent) {
		if (!root?.contains(e.target as Node)) close();
	}
	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape') close();
	}
	function openPanel() {
		open = true;
		document.addEventListener('pointerdown', onDoc, true);
		document.addEventListener('keydown', onKey);
	}
	function close() {
		open = false;
		if (typeof document === 'undefined') return;
		document.removeEventListener('pointerdown', onDoc, true);
		document.removeEventListener('keydown', onKey);
	}
	onDestroy(close);
</script>

<div class="ms" bind:this={root}>
	<button
		type="button"
		class="trigger"
		class:active={selected.length > 0}
		aria-haspopup="listbox"
		aria-expanded={open}
		aria-controls={id}
		aria-label="{label}: {summary}"
		onclick={() => (open ? close() : openPanel())}
	>
		<span>{summary}</span>
		<svg viewBox="0 0 10 6" width="10" height="6" aria-hidden="true" class:flip={open}><path d="M1 1l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.4" /></svg>
	</button>
	{#if open}
		<div class="panel" {id} role="listbox" aria-multiselectable="true" aria-label={label}>
			{#each options as o (o.value)}
				<label class="opt">
					<input type="checkbox" checked={selected.includes(o.value)} onchange={() => toggle(o.value)} />
					<span class="l">{o.label ?? o.value}</span>
					{#if o.count != null}<span class="n">{num(o.count)}</span>{/if}
				</label>
			{/each}
			<div class="foot">
				<button type="button" class="link" disabled={!selected.length} onclick={() => (selected = [])}>Clear</button>
				<button type="button" class="link" onclick={close}>Done</button>
			</div>
		</div>
	{/if}
</div>

<style>
	.ms {
		position: relative;
	}
	.trigger {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		width: 100%;
		min-width: 180px;
		height: 36px;
		padding: 0 12px;
		background: var(--white);
		border: 1px solid var(--grey-3);
		font: inherit;
		font-size: 13px;
		color: var(--ink);
		cursor: pointer;
		transition: border-color var(--dur-fast) var(--ease);
	}
	.trigger:hover,
	.trigger.active {
		border-color: var(--ink);
	}
	.trigger:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	svg {
		transition: transform var(--dur-fast) var(--ease);
	}
	svg.flip {
		transform: rotate(180deg);
	}
	.panel {
		position: absolute;
		top: calc(100% + 4px);
		left: 0;
		z-index: 50;
		min-width: 100%;
		width: max-content;
		background: var(--white);
		border: 1px solid var(--ink);
		box-shadow: 0 6px 18px rgb(10 10 10 / 0.12);
		padding: 6px 0;
	}
	.opt {
		display: grid;
		grid-template-columns: 16px 1fr auto;
		gap: 10px;
		align-items: center;
		padding: 7px 12px;
		font-size: 13px;
		cursor: pointer;
	}
	.opt:hover {
		background: var(--grey-1);
	}
	.opt input {
		width: 14px;
		height: 14px;
		margin: 0;
		accent-color: var(--ink);
	}
	.n {
		font-variant-numeric: tabular-nums;
		font-size: 12px;
		color: var(--grey-2);
	}
	.foot {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		margin-top: 4px;
		padding: 8px 12px 2px;
		border-top: 1px solid var(--grey-3);
	}
	.link {
		background: none;
		border: 0;
		padding: 0;
		font: inherit;
		font-size: 11px;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--ink);
		cursor: pointer;
	}
	.link:disabled {
		color: var(--grey-2);
		cursor: default;
	}
	@media (prefers-reduced-motion: reduce) {
		.trigger,
		svg {
			transition: none;
		}
	}
</style>
