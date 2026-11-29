<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import Star from '$lib/components/Star.svelte';
	import { aud, dt, sydZone } from '../fmt';
	import { describe, type LossCheck, type LossRow, type Sale } from './types';

	let {
		sale,
		check,
		busy = false,
		onback,
		onconfirm
	}: { sale: Sale; check: LossCheck; busy?: boolean; onback: () => void; onconfirm: (confirmLoss: string | null) => void } = $props();

	let typed = $state('');
	const included = $derived(check.variants.filter((r) => !sale.exclude_variant_ids.includes(r.variant_id)));
	const loss = $derived(included.filter((r) => r.flag === 'loss'));
	const thin = $derived(included.filter((r) => r.flag === 'thin'));
	const flagged = $derived<LossRow[]>([...loss, ...thin]);
	const products = $derived(new Set(included.map((r) => r.product_id)).size);
	const needsPhrase = $derived(loss.length > 0);
	const ok = $derived(!needsPhrase || typed === 'CONFIRM LOSS');
	const startsLater = $derived(!!sale.starts_at && new Date(sale.starts_at) > new Date());
	const impact = $derived(check.summary.margin_impact_aud);
</script>

<section class="confirm" aria-labelledby="cf-title">
	<header>
		<p class="label">Step 2 of 2 · Review</p>
		<h2 id="cf-title">Confirm “{sale.name || 'Untitled'}”</h2>
		<p class="lede">{describe(sale, aud)} · {startsLater ? 'Scheduled' : 'Goes live immediately'} · all transitions are audited.</p>
	</header>

	<div class="kpis">
		<div><p class="label">Products</p><p class="k">{products}</p></div>
		<div><p class="label">Variants Affected</p><p class="k">{included.length}</p><p class="d">{sale.exclude_variant_ids.length} excluded</p></div>
		<div class:bad={loss.length > 0}><p class="label">Loss Items<Info term="loss_flag" /></p><p class="k">{loss.length}</p></div>
		<div class:warn={thin.length > 0}><p class="label">Thin Margin<Info term="thin_flag" /></p><p class="k">{thin.length}</p></div>
		<div><p class="label">Est. Margin Impact<Info term="margin_impact" /></p><p class="k" class:down={impact < 0}>{aud(impact)}</p><p class="d">{aud(check.summary.est_margin_before_aud)} → {aud(check.summary.est_margin_after_aud)}</p></div>
		<div><p class="label">Discount Codes<Info term="block_codes" /></p><p class="k">{sale.block_codes ? 'Blocked' : 'Allowed'}</p><p class="d">{sale.block_codes ? 'No codes during sale' : `Worst case: ${check.summary.worst_case_code ?? '—'}`}</p></div>
	</div>

	<div class="grid">
		<div class="a-card">
			<h2>Dates ({sydZone(sale.starts_at)})</h2>
			<dl>
				<dt>Starts</dt><dd class="mono">{sale.starts_at ? dt(sale.starts_at) : 'Now, on confirm'}</dd>
				<dt>Ends</dt><dd class="mono">{sale.ends_at ? dt(sale.ends_at) : 'Manual — End Now'}</dd>
			</dl>
		</div>
		<div class="a-card">
			<h2>Storefront Preview</h2>
			<div class="pv">
				{#if sale.banner_text}<div class="pv-banner">{sale.banner_text} <u>Shop The Sale</u></div>{/if}
				<div class="pv-nav"><span class="sale">Sale</span><span>Shop</span><span>Collections</span><span>Journal</span><span>About</span></div>
				<div class="pv-card">
					<div class="pv-img"><span class="pv-tag">Sale</span><span class="pv-star"><Star /></span></div>
					<p class="mono"><span class="acc">{included[0] ? aud(included[0].sale_price_aud) : '$—'}</span> <s>{included[0] ? aud(included[0].price_aud) : ''}</s></p>
				</div>
			</div>
		</div>
	</div>

	{#if flagged.length}
		<div class="a-card">
			<h2>Flagged Variants ({flagged.length})</h2>
			<div class="a-scroll">
				<table class="a-table">
					<thead><tr><th>Variant</th><th class="r">Sale Price</th><th class="r">Landed<Info term="landed_cost" /></th><th class="r">Margin</th><th>Flag</th></tr></thead>
					<tbody>
						{#each flagged as r (r.variant_id)}
							<tr class={r.flag}>
								<td>{r.product_title} — {r.variant_label} <span class="mono label">{r.sku}</span></td>
								<td class="r mono">{aud(r.sale_price_aud)}</td>
								<td class="r mono">{aud(r.landed_cost_aud)}</td>
								<td class="r mono">{aud(r.margin_aud)}</td>
								<td><span class="flag {r.flag}">{r.flag}</span></td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</div>
	{/if}

	{#if needsPhrase}
		<div class="danger">
			<p><strong>{loss.length} variant{loss.length === 1 ? '' : 's'} will sell below cost.</strong> Go back and exclude them, or type <code>CONFIRM LOSS</code> to proceed anyway.</p>
			<label class="field"><span>Type CONFIRM LOSS</span><input bind:value={typed} autocomplete="off" spellcheck="false" class="mono" /></label>
		</div>
	{/if}

	<div class="actions">
		<button class="btn ghost" onclick={onback} disabled={busy}>Back To Edit</button>
		<button class="btn go" disabled={!ok || busy || included.length === 0} onclick={() => onconfirm(needsPhrase ? typed : null)}>
			{busy ? 'Working…' : startsLater ? 'Schedule Sale' : 'Go Live'}
		</button>
	</div>
</section>

<style>
	.confirm {
		display: grid;
		gap: 20px;
	}
	header h2 {
		font-size: 32px;
		margin: 8px 0;
	}
	.lede {
		color: var(--grey-2);
		margin: 0;
	}
	.kpis .bad .k {
		color: var(--danger);
	}
	.kpis .warn .k {
		color: #c27612;
	}
	.grid {
		display: grid;
		grid-template-columns: 1fr 1.4fr;
		gap: 20px;
	}
	dl {
		display: grid;
		grid-template-columns: 80px 1fr;
		gap: 8px;
		margin: 0;
	}
	dt {
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		text-transform: uppercase;
		color: var(--grey-2);
	}
	dd {
		margin: 0;
	}
	.pv {
		border: 1px solid var(--grey-3);
	}
	.pv-banner {
		background: var(--accent);
		color: var(--white);
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 10px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		text-align: center;
		padding: 8px;
	}
	.pv-nav {
		display: flex;
		gap: 16px;
		justify-content: center;
		padding: 10px;
		border-bottom: 1px solid var(--grey-3);
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 10px;
		letter-spacing: 0.1em;
		text-transform: uppercase;
	}
	.pv-nav .sale {
		color: var(--accent);
	}
	.pv-card {
		padding: 12px;
		width: 160px;
	}
	.pv-img {
		position: relative;
		aspect-ratio: 4/5;
		background: var(--grey-1) url('/placeholders/placeholder3.jpg') center / cover;
	}
	.pv-tag {
		position: absolute;
		top: 6px;
		left: 6px;
		background: var(--accent);
		color: var(--white);
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 9px;
		padding: 2px 5px;
		text-transform: uppercase;
	}
	.pv-star {
		position: absolute;
		top: 6px;
		right: 6px;
		color: var(--accent);
	}
	.pv-card p {
		font-size: 12px;
		margin: 6px 0 0;
	}
	.acc {
		color: var(--accent);
	}
	s {
		color: var(--grey-2);
	}
	.danger {
		border: 1px solid var(--danger);
		background: #fdf0ed;
		padding: 16px;
		display: grid;
		gap: 12px;
	}
	.danger p {
		margin: 0;
	}
	.danger input {
		max-width: 260px;
	}
	code {
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		background: var(--white);
		padding: 1px 6px;
	}
	.actions {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		padding-top: 12px;
		border-top: 1px solid var(--ink);
	}
	.btn.go {
		--bg: var(--accent);
		border-color: var(--accent);
	}
	@media (max-width: 900px) {
		.grid {
			grid-template-columns: 1fr;
		}
	}
</style>
