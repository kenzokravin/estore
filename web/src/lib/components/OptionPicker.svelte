<script lang="ts">
	import type { Product } from '$lib/types';
	import { swatch, isLight, isColourOption } from '$lib/colours';

	// Size buttons + colour swatches with per-combination stock. Shared by the product page and Quick Add.
	let {
		options,
		variants,
		selected = $bindable(),
		chartFor = null,
		onchart
	}: {
		options: Product['options'];
		variants: Product['variants'];
		selected: Record<string, string>;
		/** Option name that shows the Size Chart link, if any. */
		chartFor?: string | null;
		onchart?: () => void;
	} = $props();

	// Radio names must be unique per picker: the product page and a Quick Add sheet can both be on screen.
	const uid = $props.id();

	/** In stock given the other current selections. */
	function available(name: string, value: string) {
		return variants.some(
			(v) =>
				v.in_stock &&
				v.options[name] === value &&
				options.every((o) => o.name === name || !selected[o.name] || v.options[o.name] === selected[o.name])
		);
	}
</script>

{#each options as o (o.name)}
	{@const colour = isColourOption(o.name)}
	{#if colour && o.values.length === 1}
		<p class="label single">{o.name}: <span class="cur">{o.values[0]}</span></p>
	{:else}
		<fieldset class="opt" class:colour>
			<div class="legend-row">
				<legend class="label">{o.name}{#if selected[o.name]}: <span class="cur">{selected[o.name]}</span>{/if}</legend>
				{#if onchart && o.name === chartFor}
					<button type="button" class="chart-link" aria-haspopup="dialog" onclick={onchart}>Size Chart</button>
				{/if}
			</div>
			<div class="vals">
				{#each o.values as v (v)}
					{@const ok = available(o.name, v)}
					{#if colour}
						<label class="sw" class:on={selected[o.name] === v} class:oos={!ok} title={ok ? v : `${v} — sold out in this size`}>
							<input type="radio" name="{uid}-{o.name}" value={v} bind:group={selected[o.name]} aria-label={ok ? v : `${v}, sold out in selected size`} />
							<span class="chip" class:light={isLight(v)} style:background={swatch(v)}></span>
						</label>
					{:else}
						<label class="size" class:on={selected[o.name] === v} class:oos={!ok}>
							<input type="radio" name="{uid}-{o.name}" value={v} bind:group={selected[o.name]} disabled={!ok} aria-label={ok ? v : `${v}, sold out`} />
							<span>{v}</span>
						</label>
					{/if}
				{/each}
			</div>
		</fieldset>
	{/if}
{/each}

<style>
	.single {
		margin: 0;
	}
	.cur {
		color: var(--ink);
	}
	.opt {
		border: 0;
		margin: 0;
		padding: 0;
		min-width: 0;
	}
	.legend-row {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 12px;
		margin-bottom: 10px;
	}
	.opt legend {
		padding: 0;
		float: left;
	}
	.chart-link {
		border: 0;
		padding: 0;
		background: none;
		color: var(--ink);
		cursor: pointer;
		font-family: var(--font-body);
		font-size: 11px;
		font-weight: 500;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.chart-link:hover {
		color: var(--grey-2);
	}
	.vals {
		clear: both;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(56px, 1fr));
		gap: 6px;
	}
	.colour .vals {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
	}
	label.size {
		position: relative;
		height: 44px;
		display: grid;
		place-items: center;
		border: var(--rule);
		font-size: 13px;
		font-variant-numeric: tabular-nums;
		cursor: pointer;
		transition:
			border-color var(--dur-fast) var(--ease),
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	label.size:hover {
		border-color: var(--ink);
	}
	label.size.on {
		background: var(--ink);
		color: var(--white);
		border-color: var(--ink);
	}
	label.size.oos {
		cursor: not-allowed;
		color: var(--grey-2);
		background: linear-gradient(to top left, transparent calc(50% - 0.5px), var(--grey-3) 50%, transparent calc(50% + 0.5px));
	}
	label.size.oos:hover {
		border-color: var(--grey-3);
	}
	label.size.oos span {
		text-decoration: line-through;
	}
	label.size.on.oos {
		background: var(--grey-2);
		border-color: var(--grey-2);
		color: var(--white);
	}
	.sw {
		position: relative;
		width: 32px;
		height: 32px;
		padding: 3px;
		border: 1px solid transparent;
		cursor: pointer;
		transition: border-color var(--dur-fast) var(--ease);
	}
	.sw:hover {
		border-color: var(--grey-3);
	}
	.sw.on {
		border-color: var(--ink);
	}
	.chip {
		display: block;
		width: 100%;
		height: 100%;
	}
	.chip.light {
		box-shadow: inset 0 0 0 1px var(--grey-3);
	}
	.sw.oos .chip {
		opacity: 0.35;
	}
	.sw.oos::after {
		content: '';
		position: absolute;
		inset: 3px;
		background: linear-gradient(to top left, transparent calc(50% - 0.75px), var(--ink) 50%, transparent calc(50% + 0.75px));
	}
	.vals input {
		position: absolute;
		inset: 0;
		margin: 0;
		opacity: 0;
		cursor: inherit;
	}
	.vals label:has(input:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
</style>
