<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import Info from '$lib/admin/Info.svelte';
	import Icon from '$lib/admin/Icon.svelte';
	import { adm } from '$lib/admin/api';
	import { num, pct } from '$lib/admin/fmt';
	import { categoryLabel } from '$lib/admin/google-categories';

	type Issue = { key: string; label: string; level: 'warn' | 'nudge' };
	type Row = {
		product_id: string;
		slug: string;
		title: string;
		status: string;
		score: number;
		images: number;
		description_len: number;
		specs: number;
		has_material: boolean;
		has_size_chart: boolean;
		needs_size_chart: boolean;
		variants: number;
		missing_gtin: number;
		google_category: number | null;
		issues: Issue[];
	};
	type Res = {
		threshold: number;
		summary: { products: number; avg_score: number | null; below_threshold: number; variants: number; missing_gtin: number; gtin_coverage_pct: number | null };
		items: Row[];
	};
	type Import = { ok: boolean; dry_run: boolean; updated: number; would_update?: number; unchanged: number; errors: { line: number; sku: string | null; message: string }[]; changes: { sku: string; from: string | null; to: string | null }[] };

	const FILTERS = [
		{ key: 'all', label: 'All' },
		{ key: 'needs_work', label: 'Needs Work' },
		{ key: 'images', label: 'Images' },
		{ key: 'size_chart', label: 'Size Chart' },
		{ key: 'specs', label: 'Specs' },
		{ key: 'material', label: 'Material' },
		{ key: 'description', label: 'Description' },
		{ key: 'category', label: 'Google Category' },
		{ key: 'gtin', label: 'Missing GTIN' }
	] as const;

	const filter = $derived(page.url.searchParams.get('filter') ?? 'all');
	let res = $state<Res | null>(null);
	let err = $state<string | null>(null);

	async function refresh() {
		try {
			res = await adm.get<Res>(`/agents/feed-quality?filter=${encodeURIComponent(filter)}`);
		} catch (e) {
			err = (e as Error).message;
		}
	}
	$effect(() => {
		void filter;
		refresh();
	});
	const setFilter = (f: string) => goto(f === 'all' ? '?' : `?filter=${f}`, { replaceState: true, noScroll: true, keepFocus: true });

	// ── GTIN CSV ──
	let csv = $state('');
	let imp = $state<Import | null>(null);
	let busy = $state(false);
	let fileName = $state<string | null>(null);

	async function pick(e: Event) {
		const f = (e.currentTarget as HTMLInputElement).files?.[0];
		if (!f) return;
		if (f.size > 2 * 1024 * 1024) {
			err = 'CSV must be under 2 MB.';
			return;
		}
		fileName = f.name;
		csv = await f.text();
		await runImport(true);
	}
	async function runImport(dry: boolean) {
		busy = true;
		err = null;
		try {
			imp = await adm.post<Import>('/gtin/import', { csv, dry_run: dry });
			if (!dry && imp.ok) {
				csv = '';
				fileName = null;
				await refresh();
			}
		} catch (e) {
			err = (e as Error).message;
		} finally {
			busy = false;
		}
	}

	const band = (s: number, t: number) => (s >= 90 ? 'great' : s >= t ? 'ok' : 'low');
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Agents</p><h1>Feed Quality<Info term="feed_quality" /></h1></div>
		<div class="actions">
			<a class="btn ghost a-btn" href="/agent/catalog.json" target="_blank" rel="noopener"><Icon name="doc" size={14} />&nbsp;Catalog JSON</a>
			<a class="btn ghost a-btn" href="/agent/feed.xml" target="_blank" rel="noopener"><Icon name="feed" size={14} />&nbsp;Google Feed</a>
		</div>
	</header>

	{#if err}<p class="notice err" role="alert">{err}</p>{/if}

	{#if res}
		<div class="kpis">
			<div><p class="label">Average Score</p><p class="k">{res.summary.avg_score ?? '—'}<span class="of">/100</span></p><p class="d">{num(res.summary.products)} active products</p></div>
			<div><p class="label">Needs Work</p><p class="k" class:down={res.summary.below_threshold > 0}>{num(res.summary.below_threshold)}</p><p class="d">Scoring under {res.threshold}</p></div>
			<div>
				<p class="label">GTIN Coverage<Info term="gtin" /></p>
				<p class="k">{pct(res.summary.gtin_coverage_pct, 0)}</p>
				<p class="d">{num(res.summary.missing_gtin)} of {num(res.summary.variants)} variants without one · optional</p>
			</div>
		</div>

		<div class="chips" role="group" aria-label="Filter">
			{#each FILTERS as f (f.key)}
				<button type="button" class:on={filter === f.key} aria-pressed={filter === f.key} onclick={() => setFilter(f.key)}>{f.label}</button>
			{/each}
		</div>

		<div class="scroll">
			<table class="a-table fq">
				<thead>
					<tr>
						<th>Product</th><th class="r">Score</th><th class="r">Images</th><th>Size Chart</th><th class="r">Specs</th><th>Material</th>
						<th class="r">Description</th><th>Google Category<Info term="google_category" /></th><th class="r">GTIN</th><th>To Improve</th>
					</tr>
				</thead>
				<tbody>
					{#each res.items as r (r.product_id)}
						<tr>
							<td>
								<a href="/admin/products/{r.product_id}"><strong>{r.title}</strong></a>
								{#if r.status !== 'active'}<span class="pill draft">{r.status}</span>{/if}
							</td>
							<td class="r">
								<span class="score {band(r.score, res.threshold)}" aria-label="Score {r.score} of 100">
									<span class="meter"><span style="width:{r.score}%"></span></span>{r.score}
								</span>
							</td>
							<td class="r mono" class:miss={r.images < 3}>{r.images}</td>
							<td class:miss={r.needs_size_chart && !r.has_size_chart}>{r.needs_size_chart ? (r.has_size_chart ? 'Yes' : 'Missing') : 'Not Needed'}</td>
							<td class="r mono" class:miss={r.specs < 3}>{r.specs}</td>
							<td class:miss={!r.has_material}>{r.has_material ? 'Yes' : 'Missing'}</td>
							<td class="r mono" class:miss={r.description_len < 150}>{num(r.description_len)}</td>
							<td class:miss={r.google_category == null}>{r.google_category == null ? 'Missing' : categoryLabel(r.google_category)}</td>
							<td class="r mono" class:nudge={r.missing_gtin > 0}>{r.variants - r.missing_gtin}/{r.variants}</td>
							<td>
								<ul class="issues">
									{#each r.issues as i (i.key)}<li class={i.level}>{i.label}</li>{:else}<li class="done">Agent-Ready</li>{/each}
								</ul>
							</td>
						</tr>
					{:else}
						<tr><td colspan="10" class="a-empty">Nothing matches this filter.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
		<p class="note">Missing GTINs are a nudge, not an error: feeds send <em>identifier_exists: no</em> until you have GS1 barcodes. Google categories are set per collection.</p>
	{:else if !err}
		<div class="skel" aria-hidden="true"></div>
	{/if}

	<section class="a-card gtin">
		<h2>Bulk GTIN Entry<Info term="gtin" /></h2>
		<p class="t">Download every SKU, fill in the <strong>gtin</strong> column (leave blank to clear), and upload it back. We check every row first — nothing is saved unless the whole file is valid.</p>
		<div class="row">
			<a class="btn ghost a-btn" href="/api/admin/gtin.csv" download><Icon name="download" size={14} />&nbsp;Download SKU CSV</a>
			<label class="btn ghost a-btn file">
				<Icon name="plus" size={14} />&nbsp;{fileName ?? 'Upload Filled CSV'}
				<input type="file" accept=".csv,text/csv" onchange={pick} />
			</label>
		</div>
		{#if imp}
			<div class="result" role="status">
				{#if imp.errors.length}
					<p class="notice err">{imp.errors.length} row{imp.errors.length === 1 ? '' : 's'} need fixing — nothing was saved.</p>
					<div class="a-scroll">
						<table class="a-table">
							<thead><tr><th class="r">Line</th><th>SKU</th><th>Problem</th></tr></thead>
							<tbody>
								{#each imp.errors.slice(0, 50) as e (e.line + (e.sku ?? '') + e.message)}
									<tr><td class="r mono">{e.line}</td><td class="mono">{e.sku ?? '—'}</td><td>{e.message}</td></tr>
								{/each}
							</tbody>
						</table>
					</div>
				{:else if imp.dry_run}
					<p>{num(imp.would_update ?? 0)} variant{imp.would_update === 1 ? '' : 's'} will change · {num(imp.unchanged)} unchanged.</p>
					{#if imp.changes.length}
						<ul class="changes">
							{#each imp.changes.slice(0, 12) as c (c.sku)}<li><span class="mono">{c.sku}</span> {c.from ?? 'none'} → <strong>{c.to ?? 'cleared'}</strong></li>{/each}
							{#if imp.changes.length > 12}<li>…and {imp.changes.length - 12} more</li>{/if}
						</ul>
					{/if}
					<div class="row">
						<button class="btn a-btn" disabled={busy || !imp.would_update} onclick={() => runImport(false)}>{busy ? 'Saving…' : 'Apply Changes'}</button>
						<button class="btn ghost a-btn" onclick={() => ((imp = null), (csv = ''), (fileName = null))}>Cancel</button>
					</div>
				{:else}
					<p class="notice ok">Saved {num(imp.updated)} GTIN{imp.updated === 1 ? '' : 's'}.</p>
				{/if}
			</div>
		{/if}
	</section>
</div>

<style>
	.scroll {
		overflow-x: auto;
	}
	.fq td {
		vertical-align: top;
	}
	.of {
		font-size: 14px;
		color: var(--grey-2);
		margin-left: 2px;
	}
	.score {
		display: inline-flex;
		gap: 8px;
		align-items: center;
		font-variant-numeric: tabular-nums;
		font-weight: 600;
	}
	.meter {
		width: 56px;
		height: 6px;
		background: var(--grey-1);
		display: inline-block;
	}
	.meter > span {
		display: block;
		height: 100%;
		background: var(--ink);
	}
	.score.low {
		color: var(--accent);
	}
	.score.low .meter > span {
		background: var(--accent);
	}
	.score.ok .meter > span {
		background: var(--grey-2);
	}
	.miss {
		color: var(--accent);
	}
	.nudge {
		color: var(--grey-2);
	}
	.issues {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 2px;
		font-size: 12px;
	}
	.issues .warn::before {
		content: '';
		display: inline-block;
		width: 6px;
		height: 6px;
		background: var(--accent);
		margin-right: 6px;
		vertical-align: 1px;
	}
	.issues .nudge {
		color: var(--grey-2);
	}
	.issues .nudge::before {
		content: '';
		display: inline-block;
		width: 6px;
		height: 6px;
		border: 1px solid var(--grey-2);
		margin-right: 6px;
		vertical-align: 1px;
	}
	.issues .done {
		color: var(--ok);
	}
	.note {
		font-size: 12px;
		color: var(--grey-2);
		margin: 12px 0 24px;
	}
	.gtin .t {
		margin: 0;
		font-size: 14px;
	}
	.row {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
		align-items: center;
	}
	.file {
		position: relative;
		overflow: hidden;
		cursor: pointer;
	}
	.file input {
		position: absolute;
		inset: 0;
		opacity: 0;
		cursor: pointer;
	}
	.file:focus-within {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.result {
		display: grid;
		gap: 10px;
	}
	.result p {
		margin: 0;
	}
	.changes {
		margin: 0;
		padding-left: 18px;
		font-size: 13px;
		display: grid;
		gap: 2px;
	}
	.skel {
		height: 320px;
		background: var(--grey-1);
	}
</style>
