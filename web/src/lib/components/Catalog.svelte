<script lang="ts">
	import { page } from '$app/state';
	import { tick } from 'svelte';
	import type { ProductList } from '$lib/types';
	import { GENDER_LABEL, SORTS, activeCount, clearAll, toggleIn, withParam, type Filters } from '$lib/filters';
	import { swatch, isLight } from '$lib/colours';
	import ProductGrid from './ProductGrid.svelte';
	import Icon from './Icon.svelte';
	import SortMenu from './SortMenu.svelte';
	import { smoothDetails } from '$lib/actions/smoothDetails';

	let {
		list,
		filters,
		currency,
		hideCollections = false
	}: { list: ProductList; filters: Filters; currency: string; hideCollections?: boolean } = $props();

	const url = $derived(page.url);
	const f = $derived(list.facets);
	const n = $derived(activeCount(filters) - (hideCollections ? filters.collection.length : 0));
	const per = $derived(list.per_page ?? 24);
	const pages = $derived(Math.max(1, Math.ceil(list.total / per)));
	const minor = $derived(currency === 'JPY' || currency === 'KRW' ? 1 : 100);
	const symbol = $derived(f?.price_min?.formatted.replace(/[\d.,\s]/g, '') ?? '$');

	// Price slider bounds come from the price facet, which ignores the price filter itself (disjunctive),
	// so the track doesn't shrink as you narrow it. Whole currency units, like the URL params.
	const lo = $derived(f?.price_min ? Math.floor(f.price_min.amount / minor) : 0);
	const hi = $derived(f?.price_max ? Math.ceil(f.price_max.amount / minor) : 0);
	// Handles start at the URL's bounds, else the track ends. Writable $derived (not an effect) so SSR
	// renders the right positions, and it resets on navigation while drags override it in between.
	let pmin = $derived(Math.min(Math.max(filters.price_min ?? lo, lo), hi));
	let pmax = $derived(Math.max(Math.min(filters.price_max ?? hi, hi), Math.min(Math.max(filters.price_min ?? lo, lo), hi)));
	const pos = (v: number) => (hi > lo ? ((v - lo) / (hi - lo)) * 100 : 0);
	/** Gradient stop at a thumb's centre: thumbs (16px) travel from 8px to width − 8px. */
	const stop = (v: number) => `calc(8px + (100% - 16px) * ${pos(v) / 100})`;
	const fmt = (v: number) => symbol + v.toLocaleString('en-AU');
	const dirty = $derived(pmin !== Math.max(filters.price_min ?? lo, lo) || pmax !== Math.min(filters.price_max ?? hi, hi));

	/** Hidden inputs that carry every other param through a GET form. */
	const carry = (skip: string[]) => [...url.searchParams].filter(([k]) => ![...skip, 'page'].includes(k));

	type Chip = { label: string; href: string };
	const chips = $derived.by<Chip[]>(() => {
		const out: Chip[] = [];
		if (!hideCollections)
			for (const c of filters.collection)
				out.push({ label: f?.collections.find((x) => x.slug === c)?.title ?? c, href: toggleIn(url, 'collection', filters.collection, c) });
		for (const s of filters.size) out.push({ label: `Size ${s}`, href: toggleIn(url, 'size', filters.size, s) });
		for (const g of filters.gender) out.push({ label: GENDER_LABEL[g] ?? g, href: toggleIn(url, 'gender', filters.gender, g) });
		for (const c of filters.colour) out.push({ label: c, href: toggleIn(url, 'colour', filters.colour, c) });
		if (filters.price_min || filters.price_max) {
			const u = new URL(url);
			u.searchParams.delete('price_min');
			u.searchParams.delete('price_max');
			u.searchParams.delete('page');
			out.push({
				label: `${filters.price_min ? symbol + filters.price_min : 'Any'} – ${filters.price_max ? symbol + filters.price_max : 'Any'}`,
				href: u.pathname + u.search
			});
		}
		if (filters.in_stock) out.push({ label: 'In Stock', href: withParam(url, 'in_stock', null) });
		if (filters.on_sale) out.push({ label: 'On Sale', href: withParam(url, 'on_sale', null) });
		return out;
	});

	// ── desktop Show/Hide Filters (PLAN 69): collapses the column, the grid widens; remembered per browser ──
	const HIDE_KEY = 'ss_filters_hidden';
	let hidden = $state(false);
	let ready = $state(false); // no animation when restoring the saved state on load
	$effect(() => {
		try {
			hidden = localStorage.getItem(HIDE_KEY) === '1';
		} catch {
			/* storage blocked: start shown */
		}
		requestAnimationFrame(() => requestAnimationFrame(() => (ready = true)));
	});
	function toggleHidden() {
		hidden = !hidden;
		try {
			localStorage.setItem(HIDE_KEY, hidden ? '1' : '0');
		} catch {
			/* ignore */
		}
	}

	// ── mobile drawer ──
	let drawer = $state(false);
	let opener = $state<HTMLButtonElement | null>(null);
	let closer = $state<HTMLButtonElement | null>(null);
	async function openDrawer() {
		drawer = true;
		await tick();
		closer?.focus();
	}
	function closeDrawer() {
		drawer = false;
		opener?.focus();
	}
	$effect(() => {
		if (!drawer) return;
		const prev = document.body.style.overflow;
		document.body.style.overflow = 'hidden';
		const esc = (e: KeyboardEvent) => e.key === 'Escape' && closeDrawer();
		window.addEventListener('keydown', esc);
		return () => {
			document.body.style.overflow = prev;
			window.removeEventListener('keydown', esc);
		};
	});
</script>

<div class="catalog" data-sveltekit-noscroll data-sveltekit-keepfocus>
	<div class="toolbar">
		<button class="hide-btn" type="button" aria-controls="facets" aria-expanded={!hidden} onclick={toggleHidden}>
			{#if hidden}<span class="sliders" aria-hidden="true"></span>Show Filters{#if n}<span class="num">({n})</span>{/if}{:else}<Icon name="close" size={14} />Hide Filters{/if}
		</button>
		<button bind:this={opener} class="filter-btn" type="button" aria-expanded={drawer} aria-controls="facets" onclick={openDrawer}>
			<span class="sliders" aria-hidden="true"></span>Filter{#if n}<span class="num">({n})</span>{/if}
		</button>
		<p class="label count" aria-live="polite">{list.total} {list.total === 1 ? 'Product' : 'Products'}</p>
		<div class="sort"><SortMenu value={filters.sort} /></div>
		<noscript>
			<form class="sort" method="GET" action={url.pathname}>
				{#each carry(['sort']) as [k, v] (k)}<input type="hidden" name={k} value={v} />{/each}
				<label>
					<span class="label">Sort</span>
					<select name="sort" value={filters.sort}>
						{#each SORTS as s (s.value)}<option value={s.value}>{s.label}</option>{/each}
					</select>
				</label>
				<button class="btn ghost">Apply</button>
			</form>
		</noscript>
	</div>

	{#if chips.length}
		<ul class="chips" aria-label="Active Filters">
			{#each chips as c (c.href + c.label)}
				<li><a href={c.href} aria-label="Remove filter: {c.label}">{c.label}<Icon name="close" size={11} /></a></li>
			{/each}
			<li><a class="clear" href={clearAll(url)}>Clear All</a></li>
		</ul>
	{/if}

	<div class="body" class:collapsed={hidden} class:ready>
		<aside
			id="facets"
			class="facets"
			class:open={drawer}
			inert={hidden && !drawer ? true : undefined}
			aria-label="Filters"
			role={drawer ? 'dialog' : undefined}
			aria-modal={drawer ? 'true' : undefined}
		>
			<div class="d-head">
				<h2 class="h">Filters</h2>
				<button bind:this={closer} type="button" class="x" aria-label="Close filters" onclick={closeDrawer}><Icon name="close" size={18} /></button>
			</div>

			<div class="groups">
				{#if f}
					{#if f.genders?.length || filters.gender.length}
						<details use:smoothDetails open>
							<summary class="label">Gender</summary>
							<ul class="checks">
								{#each f.genders ?? [] as g (g.value)}
									{@const on = filters.gender.includes(g.value)}
									<li>
										<a href={toggleIn(url, 'gender', filters.gender, g.value)} class:on aria-label="{GENDER_LABEL[g.value] ?? g.value}, {g.count} products{on ? ', selected' : ''}">
											<span class="box" aria-hidden="true"></span><span class="t">{GENDER_LABEL[g.value] ?? g.value}</span><span class="c">{g.count}</span>
										</a>
									</li>
								{/each}
							</ul>
						</details>
					{/if}

					{#if !hideCollections && f.collections.length}
						<details use:smoothDetails open={filters.collection.length > 0}>
							<summary class="label">Collection</summary>
							<ul class="checks">
								{#each f.collections as c (c.slug)}
									{@const on = filters.collection.includes(c.slug)}
									<li>
										{#if c.count || on}
											<a href={toggleIn(url, 'collection', filters.collection, c.slug)} class:on aria-label="{c.title}, {c.count} products{on ? ', selected' : ''}">
												<span class="box" aria-hidden="true"></span><span class="t">{c.title}</span><span class="c">{c.count}</span>
											</a>
										{:else}
											<span class="off"><span class="box" aria-hidden="true"></span><span class="t">{c.title}</span><span class="c">0</span></span>
										{/if}
									</li>
								{/each}
							</ul>
						</details>
					{/if}

					{#if f.sizes.length || filters.size.length}
						<details use:smoothDetails open>
							<summary class="label">Size</summary>
							<ul class="sizes">
								{#each f.sizes as s (s.value)}
									{@const on = filters.size.includes(s.value)}
									<li>
										{#if s.count || on}
											<a href={toggleIn(url, 'size', filters.size, s.value)} class:on aria-label="Size {s.value}, {s.count} products{on ? ', selected' : ''}">{s.value}</a>
										{:else}
											<span class="off" aria-label="Size {s.value}, none available">{s.value}</span>
										{/if}
									</li>
								{/each}
								{#each filters.size.filter((v) => !f.sizes.some((s) => s.value === v)) as v (v)}
									<li><a href={toggleIn(url, 'size', filters.size, v)} class="on" aria-label="Size {v}, 0 products, selected">{v}</a></li>
								{/each}
							</ul>
						</details>
					{/if}

					{#if f.colours.length || filters.colour.length}
						<details use:smoothDetails open={filters.colour.length > 0}>
							<summary class="label">Colour</summary>
							<!-- Palette only: the colour name lives in the tooltip + accessible label. -->
							<ul class="palette">
								{#each f.colours as c (c.value)}
									{@const on = filters.colour.includes(c.value)}
									<li>
										<a
											href={toggleIn(url, 'colour', filters.colour, c.value)}
											class="sw"
											class:on
											class:light={isLight(c.value)}
											style:background={swatch(c.value)}
											title="{c.value} ({c.count})"
											aria-label="{c.value}, {c.count} products{on ? ', selected' : ''}"
										></a>
									</li>
								{/each}
							</ul>
						</details>
					{/if}

					<details use:smoothDetails open>
						<summary class="label">Price</summary>
						<form class="price" method="GET" action={url.pathname}>
							{#each carry(['price_min', 'price_max']) as [k, v] (k)}<input type="hidden" name={k} value={v} />{/each}
							{#if hi > lo}
								<p class="pr-vals" aria-hidden="true"><span>{fmt(pmin)}</span><span>{fmt(pmax)}</span></p>
								<div class="range" style:--a={stop(pmin)} style:--b={stop(pmax)}>
									<span class="track" aria-hidden="true"></span>
									<!-- Two stacked range inputs; only the thumbs take pointer events. A bound left at the
									     track's end isn't sent, so it means "Any" rather than today's min/max. -->
									<input
										type="range"
										class="lo"
										class:top={pos(pmin) > 50}
										name={pmin > lo ? 'price_min' : undefined}
										min={lo}
										max={hi}
										step="1"
										bind:value={pmin}
										oninput={() => (pmin = Math.min(pmin, pmax))}
										aria-label="Minimum price ({currency})"
										aria-valuetext={fmt(pmin)}
									/>
									<input
										type="range"
										class="hi"
										name={pmax < hi ? 'price_max' : undefined}
										min={lo}
										max={hi}
										step="1"
										bind:value={pmax}
										oninput={() => (pmax = Math.max(pmax, pmin))}
										aria-label="Maximum price ({currency})"
										aria-valuetext={fmt(pmax)}
									/>
								</div>
								<button class="btn ghost go" disabled={!dirty}>Apply</button>
							{:else}
								<p class="label">{f.price_min ? fmt(lo) : 'No prices'}</p>
							{/if}
						</form>
					</details>

					<details use:smoothDetails open>
						<summary class="label">Availability</summary>
						<ul class="checks">
							<li>
								<a href={withParam(url, 'in_stock', filters.in_stock ? null : '1')} class:on={filters.in_stock} aria-label="In stock only, {f.in_stock} products{filters.in_stock ? ', selected' : ''}">
									<span class="box" aria-hidden="true"></span><span class="t">In Stock</span><span class="c">{f.in_stock}</span>
								</a>
							</li>
							<li>
								<a href={withParam(url, 'on_sale', filters.on_sale ? null : '1')} class:on={filters.on_sale} aria-label="On sale, {f.on_sale} products{filters.on_sale ? ', selected' : ''}">
									<span class="box" aria-hidden="true"></span><span class="t">On Sale</span><span class="c">{f.on_sale}</span>
								</a>
							</li>
						</ul>
					</details>
				{:else}
					<p class="label">Filters unavailable offline.</p>
				{/if}
			</div>

			<div class="d-foot">
				<a class="btn ghost" href={clearAll(url)}>Clear All</a>
				<button type="button" class="btn" onclick={closeDrawer}>Show {list.total} {list.total === 1 ? 'Result' : 'Results'}</button>
			</div>
		</aside>
		{#if drawer}<button type="button" class="scrim" aria-label="Close filters" tabindex="-1" onclick={closeDrawer}></button>{/if}

		<div class="results">
			{#if list.items.length}
				<ProductGrid products={list.items} cols={3} tight />
				{#if pages > 1}
					<nav class="pager" aria-label="Pagination">
						{#if filters.page > 1}<a class="btn ghost" href={withParam(url, 'page', filters.page - 1 > 1 ? String(filters.page - 1) : null)} rel="prev">Previous</a>{/if}
						<span class="label">Page {filters.page} Of {pages}</span>
						{#if filters.page < pages}<a class="btn ghost" href={withParam(url, 'page', String(filters.page + 1))} rel="next">Next</a>{/if}
					</nav>
				{/if}
			{:else}
				<div class="empty">
					<h2 class="h">No Matches</h2>
					<p>Nothing fits those filters. Try removing one, or start over.</p>
					<a class="btn" href={clearAll(url)}>Clear All Filters</a>
				</div>
			{/if}
		</div>
	</div>
</div>

<style>
	.toolbar {
		display: flex;
		align-items: center;
		gap: 16px;
		padding: 10px 0;
		border-top: var(--rule-ink);
	}
	.count {
		margin: 0 0 0 auto;
		white-space: nowrap;
	}
	.hide-btn {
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
		font-size: 13px;
		font-weight: 600;
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}
	.hide-btn:hover {
		text-decoration: underline;
		text-underline-offset: 4px;
	}
	.hide-btn .num {
		font-variant-numeric: tabular-nums;
	}
	.filter-btn {
		display: none;
		align-items: center;
		gap: 8px;
		height: 36px;
		padding: 0 14px;
		border: var(--rule-ink);
		background: var(--white);
		color: var(--ink);
		cursor: pointer;
		font-family: var(--font-body);
		font-size: 11px;
		font-weight: 600;
		letter-spacing: 0.1em;
		text-transform: uppercase;
	}
	.filter-btn .num {
		font-variant-numeric: tabular-nums;
	}
	.sliders {
		width: 12px;
		height: 8px;
		border-top: 1px solid currentColor;
		border-bottom: 1px solid currentColor;
		position: relative;
	}
	.sliders::after {
		content: '';
		position: absolute;
		left: 0;
		right: 0;
		top: 3px;
		border-top: 1px solid currentColor;
	}
	.sort {
		margin-left: 8px;
	}
	.sort label {
		display: flex;
		align-items: center;
		gap: 10px;
	}
	.sort select {
		height: 34px;
		border: var(--rule);
		border-radius: 0;
		background: var(--white);
		padding: 0 10px;
		font-family: var(--font-body);
		font-size: 11px;
		font-weight: 500;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		cursor: pointer;
	}
	.chips {
		list-style: none;
		margin: 0;
		padding: 12px 0 0;
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.chips a {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		height: 30px;
		padding: 0 10px 0 12px;
		background: var(--ink);
		color: var(--white);
		font-size: 11px;
		font-weight: 500;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		font-variant-numeric: tabular-nums;
		transition: opacity var(--dur-fast) var(--ease);
	}
	.chips a:hover {
		opacity: 0.8;
	}
	.chips a.clear {
		background: none;
		color: var(--ink);
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.body {
		--fw: 375px; /* filter column */
		--fgap: clamp(32px, 4vw, 64px); /* column → grid, Vibram-style breathing room */
		display: grid;
		grid-template-columns: var(--fw) minmax(0, 1fr);
		column-gap: var(--fgap);
		padding-top: 32px;
	}
	/* Show/Hide (desktop only): the column animates to 0 and the grid widens (snappier than the reference's 0.5s). */
	@media (min-width: 1024px) {
		.body.ready {
			transition:
				grid-template-columns var(--dur) var(--ease),
				column-gap var(--dur) var(--ease);
		}
		.body.collapsed {
			grid-template-columns: 0px minmax(0, 1fr);
			column-gap: 0px;
		}
		.facets {
			transition: opacity var(--dur-fast) var(--ease) 80ms;
		}
		.collapsed .facets {
			opacity: 0;
			pointer-events: none;
			transition-delay: 0ms; /* fade out first when hiding, fade in after the column opens when showing */
		}
		/* Keep the options laid out at full width while the column animates (clipped, never re-wrapped). */
		.groups {
			min-width: calc(var(--fw) - 32px);
		}
	}
	.facets {
		align-self: start;
		position: sticky;
		top: calc(var(--header-h) + 16px);
		max-height: calc(100vh - var(--header-h) - 32px);
		overflow-y: auto;
		overflow-x: hidden;
		scrollbar-gutter: stable; /* the scrollbar always has its own lane: opening/closing groups never changes the width */
		display: flex;
		flex-direction: column;
		padding-right: 12px; /* room between the options and the scrollbar */
	}
	/* House-accent scrollbar on the filter column (desktop) and drawer (mobile). */
	.facets,
	.groups {
		scrollbar-width: thin;
		scrollbar-color: var(--accent) transparent;
	}
	.facets::-webkit-scrollbar,
	.groups::-webkit-scrollbar {
		width: 6px;
	}
	.facets::-webkit-scrollbar-track,
	.groups::-webkit-scrollbar-track {
		background: transparent;
	}
	.facets::-webkit-scrollbar-thumb,
	.groups::-webkit-scrollbar-thumb {
		background: var(--accent);
		border-radius: 3px;
	}
	.d-head,
	.d-foot {
		display: none;
	}
	details {
		border-bottom: var(--rule-ink);
		padding: 22px 0 28px;
	}
	details:not([open]) {
		padding-bottom: 8px;
	}
	summary {
		list-style: none;
		cursor: pointer;
		display: flex;
		justify-content: space-between;
		color: var(--ink);
		padding: 2px 0 18px;
		font-size: 16px;
		font-weight: 600;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	summary::after {
		content: '−';
		font-size: 20px;
		line-height: 1;
	}
	details:not([open]) summary::after,
	.facets :global(details[data-closing] > summary::after) {
		content: '+';
	}
	.checks,
	.sizes {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.checks a,
	.checks .off {
		display: grid;
		grid-template-columns: 20px 1fr auto;
		align-items: center;
		gap: 15px;
		padding: 10px 0;
		font-size: 18px;
	}
	.checks .off {
		color: var(--grey-2);
	}
	.checks .c {
		font-size: 14px;
		color: var(--grey-2);
		font-variant-numeric: tabular-nums;
	}
	.box {
		width: 20px;
		height: 20px;
		border: 1px solid var(--grey-2);
		position: relative;
		transition:
			background var(--dur-fast) var(--ease),
			border-color var(--dur-fast) var(--ease);
	}
	.checks a:hover .box {
		border-color: var(--ink);
	}
	.checks a.on .box {
		background: var(--ink);
		border-color: var(--ink);
	}
	.checks a.on .box::after {
		content: '';
		position: absolute;
		left: 6px;
		top: 2px;
		width: 6px;
		height: 11px;
		border: solid var(--white);
		border-width: 0 2px 2px 0;
		transform: rotate(45deg);
	}
	.checks a.on .t {
		font-weight: 600;
	}
	.palette {
		list-style: none;
		margin: 0;
		padding: 4px 0 2px 3px; /* room for the selected ring */
		display: grid;
		grid-template-columns: repeat(auto-fill, 38px);
		gap: 16px;
	}
	.palette .sw {
		display: block;
		width: 38px;
		height: 38px;
		transition: outline-color var(--dur-fast) var(--ease);
		outline: 1px solid transparent;
		outline-offset: 3px;
	}
	.sw.light {
		box-shadow: inset 0 0 0 1px var(--grey-3);
	}
	.palette .sw:hover {
		outline-color: var(--grey-2);
	}
	.palette .sw.on {
		outline: 2px solid var(--ink);
	}
	.palette .sw:focus-visible {
		outline: 2px solid var(--accent);
	}
	.sizes {
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		gap: 12px;
	}
	.sizes a,
	.sizes .off {
		display: grid;
		place-items: center;
		height: 52px;
		border: var(--rule);
		font-size: 17px;
		font-variant-numeric: tabular-nums;
		transition:
			border-color var(--dur-fast) var(--ease),
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	.sizes a:hover {
		border-color: var(--ink);
	}
	.sizes a.on {
		background: var(--ink);
		border-color: var(--ink);
		color: var(--white);
	}
	.sizes .off {
		color: var(--grey-3);
		text-decoration: line-through;
	}
	.price {
		display: grid;
		gap: 14px;
	}
	.pr-vals {
		display: flex;
		justify-content: space-between;
		margin: 0;
		font-size: 18px;
		font-variant-numeric: tabular-nums;
	}
	.range {
		position: relative;
		height: 24px;
	}
	.track {
		position: absolute;
		inset: 50% 0 auto;
		height: 2px;
		translate: 0 -50%;
		background: linear-gradient(to right, var(--grey-3) var(--a), var(--ink) var(--a) var(--b), var(--grey-3) var(--b));
	}
	.range input {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		margin: 0;
		background: none;
		pointer-events: none;
		-webkit-appearance: none;
		appearance: none;
	}
	.range input.top {
		z-index: 1; /* min thumb on top when it's pushed right, so it can be dragged back off a stacked max thumb */
	}
	.range input::-webkit-slider-runnable-track {
		background: none;
		height: 100%;
	}
	.range input::-moz-range-track {
		background: none;
	}
	.range input::-webkit-slider-thumb {
		-webkit-appearance: none;
		pointer-events: auto;
		box-sizing: border-box;
		width: 16px;
		height: 16px;
		margin-top: 4px;
		border: 2px solid var(--ink);
		background: var(--white);
		cursor: grab;
	}
	.range input::-moz-range-thumb {
		pointer-events: auto;
		width: 12px;
		height: 12px;
		border: 2px solid var(--ink);
		border-radius: 0;
		background: var(--white);
		cursor: grab;
	}
	.range input:focus-visible::-webkit-slider-thumb {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.range input:focus-visible::-moz-range-thumb {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.range input:focus {
		outline: none;
	}
	.price .go {
		height: 50px;
	}
	.scrim {
		display: none;
	}
	.empty {
		padding: 48px 0 80px;
		max-width: 44ch;
	}
	.empty h2 {
		font-size: 28px;
		margin-bottom: 12px;
	}
	.empty p {
		color: var(--grey-2);
		margin-bottom: 24px;
	}
	.pager {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 20px;
		padding: 48px 0 0;
	}

	@media (max-width: 1023px) {
		.filter-btn {
			display: inline-flex;
		}
		.hide-btn {
			display: none;
		}
		.body {
			grid-template-columns: minmax(0, 1fr);
			padding-top: 20px;
		}
		.facets {
			position: fixed;
			z-index: 80;
			inset: 0 auto 0 0;
			align-self: stretch;
			height: 100dvh;
			width: min(400px, 88vw);
			max-height: none;
			background: var(--white);
			border-right: var(--rule-ink);
			transform: translateX(-100%);
			visibility: hidden;
			transition:
				transform var(--dur-slow) var(--ease),
				visibility 0s linear var(--dur-slow);
			overflow: hidden;
		}
		.facets.open {
			transform: none;
			visibility: visible;
			transition: transform var(--dur-slow) var(--ease);
		}
		.d-head {
			display: flex;
			justify-content: space-between;
			align-items: center;
			padding: 0 var(--gutter);
			height: 56px;
			border-bottom: var(--rule);
			flex: none;
		}
		.d-head h2 {
			font-size: 20px;
		}
		.x {
			width: 40px;
			height: 40px;
			margin-right: -10px;
			display: grid;
			place-items: center;
			border: 0;
			background: none;
			cursor: pointer;
			color: var(--ink);
		}
		.groups {
			flex: 1;
			overflow-y: auto;
			padding: 20px var(--gutter);
		}
		.d-foot {
			display: grid;
			grid-template-columns: auto 1fr;
			gap: 8px;
			padding: 12px var(--gutter);
			border-top: var(--rule-ink);
			flex: none;
		}
		.d-foot .btn {
			height: 48px;
			padding: 0 18px;
		}
		.scrim {
			display: block;
			position: fixed;
			inset: 0;
			z-index: 79;
			border: 0;
			background: rgba(10, 10, 10, 0.4);
			animation: fade var(--dur) var(--ease);
		}
		.sizes {
			grid-template-columns: repeat(5, 1fr);
		}
		.sizes a,
		.sizes .off {
			height: 44px;
		}
		.checks a,
		.checks .off {
			padding: 10px 0;
		}
	}
	@media (max-width: 520px) {
		.sort .label {
			display: none;
		}
		.sort select {
			max-width: 150px;
		}
		.toolbar {
			gap: 10px;
		}
	}
	@keyframes fade {
		from {
			opacity: 0;
		}
	}
</style>
