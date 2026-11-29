<script lang="ts">
	import { page } from '$app/state';
	import { SORTS, withParam } from '$lib/filters';

	// Sort dropdown (PLAN 69): grey "Sort" label + borderless ink value; the menu eases open/closed.
	// Options are plain links (work without JS); the trigger is a disclosure button.
	let { value = '' }: { value?: string } = $props();

	const uid = $props.id();
	let open = $state(false);
	let root = $state<HTMLDivElement | null>(null);
	let trigger = $state<HTMLButtonElement | null>(null);
	const current = $derived(SORTS.find((s) => s.value === value) ?? SORTS[0]);

	function close(focus = false) {
		open = false;
		if (focus) trigger?.focus();
	}
	function items() {
		return [...(root?.querySelectorAll<HTMLAnchorElement>('[role="menu"] a') ?? [])];
	}
	function onkey(e: KeyboardEvent) {
		if (!open) {
			if (e.key === 'ArrowDown' && document.activeElement === trigger) {
				e.preventDefault();
				open = true;
				requestAnimationFrame(() => (items().find((a) => a.getAttribute('aria-current')) ?? items()[0])?.focus());
			}
			return;
		}
		if (e.key === 'Escape') {
			e.preventDefault();
			close(true);
		} else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			e.preventDefault();
			const list = items();
			const i = list.indexOf(document.activeElement as HTMLAnchorElement);
			const next = e.key === 'ArrowDown' ? (i + 1) % list.length : (i - 1 + list.length) % list.length;
			list[next]?.focus();
		}
	}
</script>

<svelte:window
	onclick={(e) => open && root && !root.contains(e.target as Node) && close()}
	onkeydown={onkey}
/>

<div class="sortmenu" bind:this={root} onfocusout={(e) => open && root && !root.contains(e.relatedTarget as Node) && close()}>
	<button
		bind:this={trigger}
		type="button"
		class="trigger"
		aria-haspopup="menu"
		aria-expanded={open}
		aria-controls="{uid}-menu"
		onclick={() => (open = !open)}
	>
		<span class="label">Sort</span>
		<span class="val">{current.label}</span>
		<svg class="chev" class:up={open} viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M2.5 4.5 6 8l3.5-3.5" fill="none" stroke="currentColor" stroke-width="1.5" /></svg>
	</button>
	<ul id="{uid}-menu" class="menu" class:open role="menu" aria-label="Sort products">
		{#each SORTS as s (s.value)}
			<li role="none">
				<a
					role="menuitem"
					href={withParam(page.url, 'sort', s.value || null)}
					tabindex={open ? 0 : -1}
					aria-current={s.value === current.value ? 'true' : undefined}
					onclick={() => close()}>{s.label}</a
				>
			</li>
		{/each}
	</ul>
</div>

<style>
	.sortmenu {
		position: relative;
	}
	.trigger {
		display: inline-flex;
		align-items: center;
		gap: 10px;
		height: 36px;
		padding: 0;
		border: 0;
		background: none;
		color: var(--ink);
		cursor: pointer;
		font-family: var(--font-body);
	}
	.trigger .label {
		margin: 0;
	}
	.val {
		font-size: 13px;
		font-weight: 600;
		letter-spacing: 0.06em;
		text-transform: uppercase;
	}
	.trigger:hover .val {
		text-decoration: underline;
		text-underline-offset: 4px;
	}
	.chev {
		transition: transform var(--dur) var(--ease);
	}
	.chev.up {
		transform: rotate(180deg);
	}
	/* Always rendered (links work without JS); eases in/out with opacity + a short drop + slight scale. */
	.menu {
		position: absolute;
		z-index: 30;
		top: calc(100% + 6px);
		right: 0;
		min-width: 220px;
		margin: 0;
		padding: 6px 0;
		list-style: none;
		background: var(--white);
		box-shadow: 0 10px 30px rgb(10 10 10 / 0.12), 0 1px 3px rgb(10 10 10 / 0.08);
		transform-origin: top right;
		opacity: 0;
		visibility: hidden;
		transform: translateY(-6px) scale(0.98);
		transition:
			opacity var(--dur) var(--ease),
			transform var(--dur) var(--ease),
			visibility 0s linear var(--dur);
	}
	.menu.open {
		opacity: 1;
		visibility: visible;
		transform: none;
		transition:
			opacity var(--dur) var(--ease),
			transform var(--dur) var(--ease),
			visibility 0s;
	}
	.menu a {
		display: block;
		padding: 11px 18px;
		font-size: 13px;
		font-weight: 500;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--grey-2);
		white-space: nowrap;
		transition:
			color var(--dur-fast) var(--ease),
			background var(--dur-fast) var(--ease);
	}
	.menu a:hover,
	.menu a:focus-visible {
		color: var(--ink);
		background: var(--grey-1);
		outline: none;
	}
	.menu a[aria-current='true'] {
		color: var(--ink);
		font-weight: 600;
	}
</style>
