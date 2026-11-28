<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { CURRENCIES, CURRENCY_NAMES, type Currency } from '$lib/currency';
	import Flag from './Flag.svelte';

	let {
		value,
		id = 'currency',
		placement = 'down',
		align = 'end'
	}: { value: string; id?: string; placement?: 'down' | 'up'; align?: 'start' | 'end' } = $props();

	let open = $state(false);
	let active = $state(0);
	let pending = $state<string | null>(null);
	let root = $state<HTMLElement | null>(null);
	let btn = $state<HTMLButtonElement | null>(null);
	let listEl = $state<HTMLUListElement | null>(null);

	const current = $derived((pending ?? value) as Currency);
	const name = (c: string) => CURRENCY_NAMES[c as Currency] ?? c;

	function show() {
		active = Math.max(0, CURRENCIES.indexOf(current));
		open = true;
		queueMicrotask(() => listEl?.focus());
	}
	function hide(refocus = true) {
		open = false;
		if (refocus) btn?.focus();
	}

	async function choose(c: string) {
		hide();
		if (c === value) return;
		pending = c;
		document.cookie = `ss_cur=${c}; path=/; max-age=31536000; samesite=lax`;
		await invalidateAll();
		pending = null;
	}

	function onButtonKey(e: KeyboardEvent) {
		if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			e.preventDefault();
			show();
		}
	}

	function onListKey(e: KeyboardEvent) {
		const n = CURRENCIES.length;
		if (e.key === 'ArrowDown') active = (active + 1) % n;
		else if (e.key === 'ArrowUp') active = (active - 1 + n) % n;
		else if (e.key === 'Home') active = 0;
		else if (e.key === 'End') active = n - 1;
		else if (e.key === 'Enter' || e.key === ' ') choose(CURRENCIES[active]);
		else if (e.key === 'Escape' || e.key === 'Tab') {
			if (e.key === 'Escape') e.preventDefault();
			hide(e.key === 'Escape');
			return;
		} else if (/^[a-z]$/i.test(e.key)) {
			const i = CURRENCIES.findIndex((c) => c.startsWith(e.key.toUpperCase()));
			if (i >= 0) active = i;
		} else return;
		e.preventDefault();
		listEl?.querySelector<HTMLElement>(`[data-i="${active}"]`)?.scrollIntoView({ block: 'nearest' });
	}

	$effect(() => {
		if (!open) return;
		const away = (e: PointerEvent) => {
			if (root && !root.contains(e.target as Node)) hide(false);
		};
		document.addEventListener('pointerdown', away);
		return () => document.removeEventListener('pointerdown', away);
	});
</script>

<div class="cur" class:up={placement === 'up'} class:start={align === 'start'} bind:this={root}>
	<button
		bind:this={btn}
		{id}
		type="button"
		class="trigger"
		aria-haspopup="listbox"
		aria-expanded={open}
		aria-controls="{id}-list"
		aria-label="Currency: {name(current)} ({current})"
		onclick={() => (open ? hide() : show())}
		onkeydown={onButtonKey}
	>
		<Flag currency={current} />
		<span class="code">{current}</span>
		<span class="chev" aria-hidden="true"></span>
	</button>
	{#if open}
		<ul
			bind:this={listEl}
			id="{id}-list"
			class="list"
			role="listbox"
			tabindex="-1"
			aria-label="Choose Currency"
			aria-activedescendant="{id}-opt-{active}"
			onkeydown={onListKey}
		>
			{#each CURRENCIES as c, i (c)}
				<li
					id="{id}-opt-{i}"
					data-i={i}
					role="option"
					aria-selected={c === current}
					class:active={i === active}
					onclick={() => choose(c)}
					onkeydown={() => {}}
					onpointermove={() => (active = i)}
				>
					<Flag currency={c} />
					<span class="code">{c}</span>
					<span class="name">{name(c)}</span>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<style>
	.cur {
		position: relative;
		display: inline-block;
	}
	.trigger {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 28px;
		padding: 0 2px;
		border: 0;
		background: none;
		color: inherit;
		cursor: pointer;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		font-weight: 500;
		letter-spacing: 0.08em;
	}
	.chev {
		width: 5px;
		height: 5px;
		border-right: 1px solid currentColor;
		border-bottom: 1px solid currentColor;
		transform: translateY(-2px) rotate(45deg);
		transition: transform var(--dur-fast) var(--ease);
		margin-left: 1px;
	}
	[aria-expanded='true'] .chev {
		transform: translateY(1px) rotate(225deg);
	}
	.list {
		position: absolute;
		top: calc(100% + 6px);
		right: 0;
		z-index: 60;
		min-width: 220px;
		max-height: min(400px, 70vh);
		overflow-y: auto;
		margin: 0;
		padding: 4px 0;
		list-style: none;
		background: var(--white);
		color: var(--ink);
		border: var(--rule-ink);
		animation: pop var(--dur-fast) var(--ease);
	}
	.up .list {
		top: auto;
		bottom: calc(100% + 6px);
	}
	.start .list {
		right: auto;
		left: 0;
	}
	.list:focus {
		outline: none;
	}
	.list:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	li {
		position: relative;
		display: grid;
		grid-template-columns: 16px 34px 1fr;
		align-items: center;
		gap: 10px;
		padding: 8px 14px;
		cursor: pointer;
		font-size: 13px;
		text-transform: none;
		letter-spacing: 0;
	}
	li .code {
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		font-weight: 600;
		letter-spacing: 0.08em;
	}
	li .name {
		color: var(--grey-2);
		white-space: nowrap;
	}
	li.active {
		background: var(--grey-1);
	}
	li[aria-selected='true'] .name {
		color: var(--ink);
	}
	li[aria-selected='true']::after {
		content: '';
		position: absolute;
		left: 0;
		width: 2px;
		height: 20px;
		background: var(--ink);
	}
	@keyframes pop {
		from {
			opacity: 0;
			transform: translateY(-4px);
		}
	}
	.up .list {
		animation-name: popup;
	}
	@keyframes popup {
		from {
			opacity: 0;
			transform: translateY(4px);
		}
	}
</style>
