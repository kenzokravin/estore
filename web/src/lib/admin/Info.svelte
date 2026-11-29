<script lang="ts" module>
	// Only one tooltip open at a time across the admin.
	let closeCurrent: (() => void) | null = null;
	let seq = 0;
</script>

<script lang="ts">
	import { onDestroy, tick } from 'svelte';
	import { GLOSSARY, type Term } from './glossary';

	/** `more`: extra terms listed under the main one (e.g. every RFM segment in one popover). */
	let { term, more = [] }: { term: Term; more?: Term[] } = $props();

	const entry = $derived(GLOSSARY[term]);
	const id = `info-${++seq}`;

	let btn = $state<HTMLElement | null>(null);
	let tip = $state<HTMLElement | null>(null);
	let open = $state(false);
	let shown = $state(false); // drives the fade (set a frame after open)
	let pinned = false;
	let hideTimer: ReturnType<typeof setTimeout> | undefined;
	let top = $state(0);
	let left = $state(0);
	let placement = $state<'below' | 'above'>('below');

	const GAP = 8;
	const EDGE = 8;

	function place() {
		if (!btn || !tip) return;
		const b = btn.getBoundingClientRect();
		const t = tip.getBoundingClientRect();
		const vw = document.documentElement.clientWidth;
		const vh = document.documentElement.clientHeight;
		const below = b.bottom + GAP;
		const above = b.top - GAP - t.height;
		placement = below + t.height > vh - EDGE && above >= EDGE ? 'above' : 'below';
		top = Math.max(EDGE, placement === 'below' ? below : above);
		left = Math.min(Math.max(EDGE, b.left + b.width / 2 - t.width / 2), vw - t.width - EDGE);
	}

	function onDocPointer(e: PointerEvent) {
		const n = e.target as Node;
		if (btn?.contains(n) || tip?.contains(n)) return;
		hide();
	}
	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape') hide();
	}

	function show() {
		clearTimeout(hideTimer);
		if (open) return;
		if (closeCurrent) closeCurrent();
		closeCurrent = hide;
		open = true;
		if (tip && 'showPopover' in tip) {
			try {
				tip.showPopover();
			} catch {
				/* already open or unsupported */
			}
		}
		// Measure once the `.open` class (display) is in the DOM.
		tick().then(() => {
			if (!open) return;
			place();
			requestAnimationFrame(() => (shown = true));
		});
		window.addEventListener('scroll', place, true);
		window.addEventListener('resize', place);
		document.addEventListener('pointerdown', onDocPointer, true);
		document.addEventListener('keydown', onKey);
	}

	function hide() {
		clearTimeout(hideTimer);
		pinned = false;
		if (!open) return;
		open = false;
		shown = false;
		if (tip && 'hidePopover' in tip) {
			try {
				tip.hidePopover();
			} catch {
				/* not open */
			}
		}
		if (closeCurrent === hide) closeCurrent = null;
		window.removeEventListener('scroll', place, true);
		window.removeEventListener('resize', place);
		document.removeEventListener('pointerdown', onDocPointer, true);
		document.removeEventListener('keydown', onKey);
	}

	function hideSoon() {
		if (pinned) return;
		clearTimeout(hideTimer);
		hideTimer = setTimeout(hide, 120);
	}

	function toggle(e: Event) {
		// Inside a <label> this would otherwise focus/toggle the labelled control.
		e.preventDefault();
		e.stopPropagation();
		if (pinned) hide();
		else {
			show();
			pinned = true;
		}
	}

	onDestroy(() => {
		if (typeof window !== 'undefined') hide();
	});
</script>

{#if entry}
	<!-- span[role=button], not <button>: a <button> inside a <label> would become the label's control.
	     Hover on the wrapper is a mouse nicety; focus + click/Enter cover keyboard and touch. -->
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<span
		class="info"
		onpointerenter={(e) => e.pointerType === 'mouse' && show()}
		onpointerleave={(e) => e.pointerType === 'mouse' && hideSoon()}
	>
		<span
			bind:this={btn}
			class="i"
			class:on={open}
			role="button"
			tabindex="0"
			aria-label="What is {entry.label}?"
			aria-describedby={id}
			onclick={toggle}
			onkeydown={(e) => {
				if (e.key === 'Enter' || e.key === ' ') toggle(e);
			}}
			onfocus={show}
			onblur={() => {
				pinned = false;
				hideSoon();
			}}
		>
			<svg viewBox="0 0 16 16" width="14" height="14" class="ic" aria-hidden="true" focusable="false">
				<circle cx="8" cy="8" r="7" fill="none" stroke="currentColor" stroke-width="1.25" />
				<rect x="7.3" y="7" width="1.4" height="4.6" fill="currentColor" />
				<rect x="7.3" y="4.2" width="1.4" height="1.4" fill="currentColor" />
			</svg>
		</span>
		<span
			bind:this={tip}
			{id}
			class="tip {placement}"
			class:wide={more.length > 0}
			class:open
			class:shown
			role="tooltip"
			popover="manual"
			style:top="{top}px"
			style:left="{left}px"
			onpointerdown={(e) => e.preventDefault()}
		>
			<strong>{entry.label}</strong>
			<span class="def">{entry.definition}</span>
			{#if entry.formula}<span class="f">{entry.formula}</span>{/if}
			{#if more.length}
				<dl class="more">
					{#each more as t (t)}
						{@const m = GLOSSARY[t]}
						<dt>{m.label}{#if m.formula}<span class="mf">{m.formula}</span>{/if}</dt>
						<dd>{m.definition}</dd>
					{/each}
				</dl>
			{/if}
		</span>
	</span>
{/if}

<style>
	.info {
		display: inline-flex;
		vertical-align: -0.15em;
		margin-left: 0.3em;
		line-height: 1;
		flex: none;
	}
	/* Scales with the label it sits in (tiny uppercase labels get a smaller glyph), so it never
	   stands taller than the line and pushes into the input/row below. */
	.ic {
		width: clamp(11px, 1.15em, 14px);
		height: clamp(11px, 1.15em, 14px);
	}
	/* Phones / portrait: smaller glyph and gap so it doesn't crowd or overlap neighbouring text. */
	@media (max-width: 720px), (orientation: portrait) and (max-width: 1024px) {
		.info {
			margin-left: 3px;
		}
		.ic {
			width: clamp(10px, 1.1em, 12px);
			height: clamp(10px, 1.1em, 12px);
		}
	}
	.i {
		display: inline-flex;
		color: var(--grey-2);
		cursor: help;
		border-radius: 50%;
		transition: color var(--dur-fast) var(--ease);
	}
	.i:hover,
	.i:focus-visible,
	.i.on {
		color: var(--ink);
	}
	.i:focus {
		outline: none;
	}
	.i:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.tip {
		/* Fixed layer (top layer via the popover API where supported) so tables/overflow never clip it. */
		position: fixed;
		inset: auto;
		margin: 0;
		z-index: 1000;
		display: none;
		width: max-content;
		max-width: min(300px, calc(100vw - 16px));
		padding: 12px 14px;
		background: var(--white);
		color: var(--ink);
		border: 1px solid var(--ink);
		box-shadow: 0 6px 18px rgb(10 10 10 / 0.12);
		/* Reset everything a table header / label might pass down. */
		font-family: var(--font-body);
		font-size: 13px;
		font-weight: 400;
		font-style: normal;
		font-variant-numeric: normal;
		line-height: 1.45;
		letter-spacing: normal;
		text-transform: none;
		text-align: left;
		white-space: normal;
		cursor: auto;
		opacity: 0;
		translate: 0 2px;
		transition:
			opacity var(--dur-fast, 150ms) var(--ease, ease),
			translate var(--dur-fast, 150ms) var(--ease, ease);
	}
	.tip.wide {
		max-width: min(380px, calc(100vw - 16px));
	}
	.more {
		margin: 6px 0 0;
		padding-top: 8px;
		border-top: 1px solid var(--grey-3);
		display: grid;
		gap: 2px;
	}
	.more dt {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		font-weight: 600;
		margin-top: 6px;
	}
	.more dt:first-child {
		margin-top: 0;
	}
	.mf {
		font-weight: 400;
		font-size: 11px;
		color: var(--grey-2);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.more dd {
		margin: 0;
		color: #3a3a38;
		font-size: 12px;
	}
	.tip.above {
		translate: 0 -2px;
	}
	.tip.open {
		display: grid;
		gap: 4px;
	}
	.tip.shown {
		opacity: 1;
		translate: 0 0;
	}
	strong {
		font-weight: 600;
	}
	.def {
		color: #3a3a38;
	}
	.f {
		margin-top: 4px;
		padding-top: 6px;
		border-top: 1px solid var(--grey-3);
		font-size: 12px;
		font-variant-numeric: tabular-nums;
		color: var(--ink);
	}
	@media (prefers-reduced-motion: reduce) {
		.i,
		.tip {
			transition: none;
		}
		.tip {
			translate: none;
		}
	}
</style>
