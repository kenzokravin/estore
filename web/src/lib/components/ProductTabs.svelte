<script lang="ts">
	import type { Product } from '$lib/types';
	import SpecTable from './SpecTable.svelte';
	import SizeChart from './SizeChart.svelte';
	import { collapse } from '$lib/actions/collapse';

	/** stacked: always an accordion (used in the buy column under Add To Cart). */
	let { product: p, freeShipping = '$150', stacked = false }: { product: Product; freeShipping?: string; stacked?: boolean } = $props();

	const fit = $derived(p.specs.find((s) => /^fit$/i.test(s.key))?.value ?? null);
	const tabs = $derived(
		[
			{ id: 'details', label: 'Details' },
			p.specs.length ? { id: 'specs', label: 'Specifications' } : null,
			{ id: 'fit', label: 'Size & Fit' },
			{ id: 'shipping', label: 'Shipping & Returns' }
		].filter((t): t is { id: string; label: string } => !!t)
	);

	// One open panel. Desktop renders the headers as a tab row (always one open); mobile as an
	// accordion (tap the open one to close). Same disclosure markup for both — no duplicate content.
	let open = $state<string | null>('details');
	let heads: HTMLButtonElement[] = $state([]);

	// Tab row on desktop, accordion otherwise; panels animate either way (lib/actions/collapse).
	let desktop = $state(false);
	$effect(() => {
		const mq = matchMedia('(min-width: 901px)');
		const set = () => (desktop = mq.matches);
		set();
		mq.addEventListener('change', set);
		return () => mq.removeEventListener('change', set);
	});
	const accordion = $derived(stacked || !desktop);

	function toggle(id: string) {
		open = open === id && accordion ? null : id;
	}

	function onKey(e: KeyboardEvent, i: number) {
		const n = tabs.length;
		const j = e.key === 'ArrowRight' ? (i + 1) % n : e.key === 'ArrowLeft' ? (i - 1 + n) % n : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1;
		if (j < 0) return;
		e.preventDefault();
		heads[j]?.focus();
	}
</script>

<section class="tabs" class:stacked aria-label="Product Information" style:--n={tabs.length}>
	{#each tabs as t, i (t.id)}
		<h2 class="head" style:--i={i + 1}>
			<button
				bind:this={heads[i]}
				type="button"
				id="tab-{t.id}"
				aria-expanded={open === t.id}
				aria-controls="panel-{t.id}"
				onclick={() => toggle(t.id)}
				onkeydown={(e) => onKey(e, i)}
			>
				{t.label}<span class="pm" aria-hidden="true"></span>
			</button>
		</h2>
		<!-- `hidden` here is the SSR/first-paint state; the action drives it (with animation) after mount. -->
		<div class="panel" id="panel-{t.id}" role="region" aria-labelledby="tab-{t.id}" hidden={t.id !== 'details'} use:collapse={{ show: open === t.id, accordion }}>
			{#if t.id === 'details'}
				<div class="prose desc">{@html p.description_html}</div>
			{:else if t.id === 'specs'}
				<div class="narrow"><SpecTable specs={p.specs} /></div>
			{:else if t.id === 'fit'}
				<div class="fit">
					<div class="copy">
						{#if fit}<p><span class="label">Fit</span><br />{fit}</p>{/if}
						<p>Between sizes? Size up for a relaxed fit, or down for a closer, athletic fit.</p>
						{#if p.size_chart}<p class="small">Measurements are taken flat and may vary by ±1 cm.</p>{/if}
					</div>
					{#if p.size_chart}
						<SizeChart chart={p.size_chart} caption="{p.size_chart.name ?? p.title} size chart" />
					{:else}
						<p class="small">Dimensions are listed under Specifications.</p>
					{/if}
				</div>
			{:else}
				<div class="ship">
					<div>
						<h3 class="label">Shipping</h3>
						<p>Australia-wide with Australia Post. Standard (2–7 business days) $9.95, free over {freeShipping}. Express (1–3 business days) $14.95.</p>
						<a href="/legal/shipping">Shipping Policy</a>
					</div>
					<div>
						<h3 class="label">Returns</h3>
						<p>Unworn items with tags within 30 days — start a return from your account. Your Australian Consumer Law rights always apply.</p>
						<a href="/legal/returns">Returns Policy</a>
					</div>
					<div>
						<h3 class="label">International</h3>
						<p>We ship within Australia for now. Ordering from overseas? <a href="/contact?topic=international">Contact us</a>.</p>
					</div>
				</div>
			{/if}
		</div>
	{/each}
</section>

<style>
	.head {
		margin: 0;
		font: inherit;
		text-transform: none;
		letter-spacing: 0;
	}
	.head button {
		width: 100%;
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 12px;
		padding: 18px 0;
		border: 0;
		border-bottom: var(--rule);
		background: none;
		color: var(--ink);
		cursor: pointer;
		font-family: var(--font-body);
		font-size: 12px;
		font-weight: 600;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		text-align: left;
	}
	.pm {
		position: relative;
		width: 11px;
		height: 11px;
	}
	.pm::before,
	.pm::after {
		content: '';
		position: absolute;
		left: 0;
		right: 0;
		top: 5px;
		border-top: 1px solid currentColor;
		transition: transform var(--dur) var(--ease);
	}
	.pm::after {
		transform: rotate(90deg);
	}
	[aria-expanded='true'] .pm::after {
		transform: rotate(0deg);
	}
	.panel {
		padding: 20px 0 28px;
		border-bottom: var(--rule);
	}
	.desc {
		font-size: 16px;
	}
	.narrow {
		max-width: 720px;
	}
	.fit {
		display: grid;
		gap: 24px;
	}
	.fit p {
		margin: 0 0 10px;
		font-size: 15px;
	}
	.small {
		font-size: 13px !important;
		color: var(--grey-2);
	}
	.ship {
		display: grid;
		gap: 24px;
		font-size: 15px;
	}
	.ship h3 {
		margin-bottom: 8px;
	}
	.ship p {
		margin-bottom: 8px;
	}
	.ship a {
		text-decoration: underline;
		text-underline-offset: 3px;
	}

	@media (min-width: 901px) {
		.tabs:not(.stacked) {
			display: grid;
			grid-template-columns: repeat(var(--n), auto) 1fr;
			border-top: 0;
		}
		.tabs:not(.stacked) .head {
			grid-row: 1;
			grid-column: var(--i);
		}
		.tabs:not(.stacked) .head button {
			padding: 16px 32px 14px 0;
			border-bottom: 0;
			color: var(--grey-2);
			position: relative;
			transition: color var(--dur-fast) var(--ease);
		}
		.tabs:not(.stacked) .head button:hover,
		.tabs:not(.stacked) .head button[aria-expanded='true'] {
			color: var(--ink);
		}
		.tabs:not(.stacked) .head button::after {
			content: '';
			position: absolute;
			left: 0;
			right: 32px;
			bottom: -1px;
			height: 2px;
			background: var(--ink);
			transform: scaleX(0);
			transform-origin: left;
			transition: transform var(--dur) var(--ease);
		}
		.tabs:not(.stacked) .head button[aria-expanded='true']::after {
			transform: scaleX(1);
		}
		.tabs:not(.stacked)::before {
			content: '';
			grid-row: 1;
			grid-column: 1 / -1;
			align-self: end;
			border-bottom: var(--rule-ink);
		}
		.tabs:not(.stacked) .pm {
			display: none;
		}
		.tabs:not(.stacked) .panel {
			grid-row: 2;
			grid-column: 1 / -1;
			padding: 32px 0 8px;
			border-bottom: 0;
		}
		.tabs:not(.stacked) .fit {
			grid-template-columns: minmax(0, 1fr) minmax(0, 2fr);
			gap: 48px;
		}
		.tabs:not(.stacked) .ship {
			grid-template-columns: repeat(3, minmax(0, 1fr));
			gap: 48px;
		}
	}
	.stacked {
		margin-top: 28px;
	}
	.stacked .head button {
		padding: 15px 0;
	}
	.stacked .panel {
		padding: 4px 0 20px;
	}
	.stacked .desc {
		font-size: 15px;
	}
</style>
