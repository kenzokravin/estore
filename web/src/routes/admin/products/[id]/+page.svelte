<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { adm, upload } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { CURRENCIES, WHOLE_UNITS } from '$lib/currency';
	import { gtinCheck } from '$lib/admin/gtin';
	import RichText from '$lib/admin/RichText.svelte';
	import SeoFields from '$lib/admin/SeoFields.svelte';
	import History from '$lib/admin/History.svelte';
	import Info from '$lib/admin/Info.svelte';
	import type { Image } from '$lib/types';
	import { isColourOption } from '$lib/colours';

	let { data } = $props();

	type VariantIn = {
		id?: string;
		sku: string;
		options: Record<string, string>;
		price_aud: number;
		compare_at_aud: number | null;
		stock: number;
		prices: Record<string, number>;
		gtin?: string | null;
	};
	type ProductIn = {
		id?: string;
		slug: string;
		title: string;
		subtitle: string;
		status: 'active' | 'draft' | 'archived';
		featured: boolean;
		gender: 'mens' | 'womens' | 'unisex' | 'kids' | null;
		description_html: string;
		description_json: unknown;
		specs: { key: string; value: string }[];
		options: { name: string; values: string[] }[];
		variants: VariantIn[];
		images: Image[];
		collections: string[];
		seo: { title: string; description: string; og_image: string | null };
		size_chart_id: string | null;
		size_chart?: unknown;
		related_product_ids: string[];
	};

	const blank = (): ProductIn => ({
		slug: '',
		title: '',
		subtitle: '',
		status: 'draft',
		featured: false,
		gender: null,
		description_html: '',
		description_json: null,
		specs: [{ key: 'Fabric', value: '' }],
		options: [{ name: 'Size', values: ['S', 'M', 'L', 'XL'] }],
		variants: [],
		images: [],
		collections: [],
		seo: { title: '', description: '', og_image: null },
		size_chart_id: null,
		size_chart: null,
		related_product_ids: []
	});

	const id = $derived(page.params.id ?? 'new');
	const isNew = $derived(id === 'new');
	let p = $state<ProductIn | null>(null);
	let allCollections = $state<{ slug: string; title: string }[]>([]);
	let charts = $state<{ id: string; name: string }[]>([]);
	let allProducts = $state<{ id: string; title: string; status: string }[]>([]);
	let addRelated = $state('');
	const titleOf = (pid: string) => allProducts.find((x) => x.id === pid)?.title ?? pid.slice(0, 8);
	function moveRelated(i: number, d: -1 | 1) {
		const r = p!.related_product_ids;
		const j = i + d;
		if (j < 0 || j >= r.length) return;
		[r[i], r[j]] = [r[j], r[i]];
	}
	let err = $state<string | null>(null);
	let saved = $state<string | null>(null);
	let saving = $state(false);
	let expanded = $state<number | null>(null);
	let slugTouched = $state(false);

	$effect(() => {
		const cur = id;
		untrack(() => init(cur));
	});

	function init(id: string) {
		err = null;
		if (id === 'new') {
			p = blank();
			regen();
		} else {
			load<ProductIn>(`/products/${id}`, data.demo)
				.then((r) => {
					p = { ...r, size_chart_id: r.size_chart_id ?? null, related_product_ids: r.related_product_ids ?? [] };
					slugTouched = true;
				})
				.catch((e) => (err = e.message));
		}
		load<{ items: { slug: string; title: string }[] }>('/collections', data.demo)
			.then((r) => (allCollections = r.items))
			.catch(() => {});
		load<{ items: { id: string; name: string }[] }>('/size-charts', data.demo)
			.then((r) => (charts = r.items))
			.catch(() => {});
		load<{ items: { id: string; title: string; status: string }[] }>('/products?per_page=100', data.demo)
			.then((r) => (allProducts = r.items))
			.catch(() => {});
	}

	const slugify = (s: string) => s.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
	const otherCurrencies = CURRENCIES.filter((c) => c !== 'AUD');
	const zeroDec = (c: string) => c === 'JPY' || c === 'KRW';
	// IDR/TWD: Stripe charges whole units only, so overrides are whole numbers (PLAN 50).
	const toMajor = (minor: number | null | undefined, c = 'AUD') =>
		minor == null ? '' : zeroDec(c) ? String(minor) : WHOLE_UNITS.has(c) ? String(Math.round(minor / 100)) : (minor / 100).toFixed(2);
	const toMinor = (v: string, c = 'AUD') =>
		v.trim() === '' ? null : WHOLE_UNITS.has(c) ? Math.round(Number(v)) * 100 : Math.round(Number(v) * (zeroDec(c) ? 1 : 100));
	const key = (o: Record<string, string>) => JSON.stringify(Object.entries(o).sort());

	/** Values of the product's Colour option: each photo can be tagged with one (PLAN 71). */
	const colourValues = $derived(p?.options.find((o) => isColourOption(o.name))?.values.filter(Boolean) ?? []);

	/** Rebuild variant matrix from options, preserving existing rows by option combo. */
	function regen() {
		if (!p) return;
		const opts = p.options.filter((o) => o.name && o.values.length);
		const combos = opts.reduce<Record<string, string>[]>((acc, o) => acc.flatMap((a) => o.values.map((v) => ({ ...a, [o.name]: v }))), [{}]);
		const prev = new Map(p.variants.map((v) => [key(v.options), v]));
		const base = p.variants[0];
		p.variants = combos.map((o) => {
			const ex = prev.get(key(o));
			if (ex) return ex;
			const code = (p!.slug || 'item').slice(0, 3).toUpperCase();
			return {
				sku: ['SS', code, ...Object.values(o).map((v) => v.toUpperCase().replace(/\s+/g, ''))].join('-'),
				options: o,
				price_aud: base?.price_aud ?? 0,
				compare_at_aud: base?.compare_at_aud ?? null,
				stock: 0,
				prices: { ...(base?.prices ?? {}) }
			};
		});
	}

	function setAll(field: 'price_aud' | 'stock', raw: string) {
		if (!p) return;
		const v = field === 'price_aud' ? toMinor(raw) : Number(raw);
		if (v == null || Number.isNaN(v)) return;
		// Stock: opening count for unsaved variants only; saved ones change via Adjust.
		for (const x of p.variants) if (field === 'price_aud' || !x.id) x[field] = v;
	}

	// Saved variants: stock is read-only here (the api ignores it on save, so a stale editor can't
	// overwrite sales that happened meanwhile). Changes are deltas via POST /inventory/adjust.
	const canAdjust = $derived(!!data.me);
	let adjusting = $state<string | null>(null);
	let adjQty = $state('');
	let adjReason = $state<'adjust' | 'damage' | 'count'>('count');
	let adjNote = $state('');
	let adjBusy = $state(false);
	let adjErr = $state<string | null>(null);

	function openAdjust(v: VariantIn) {
		adjusting = adjusting === v.id ? null : (v.id ?? null);
		adjQty = '';
		adjReason = 'count';
		adjNote = '';
		adjErr = null;
	}

	async function adjust(v: VariantIn) {
		const qty = Math.trunc(Number(adjQty));
		if (!v.id || !qty) return (adjErr = 'Enter a non-zero change, e.g. 5 or -2.');
		if (!adjNote.trim()) return (adjErr = 'Add a note explaining the change.');
		adjBusy = true;
		adjErr = null;
		try {
			const row = await adm.post<{ stock: number }>('/inventory/adjust', { variant_id: v.id, qty, reason: adjReason, note: adjNote.trim() });
			v.stock = row.stock;
			adjusting = null;
			saved = `Stock for ${v.sku} is now ${row.stock}`;
		} catch (x) {
			adjErr = (x as Error).message;
		} finally {
			adjBusy = false;
		}
	}

	async function addImages(e: Event) {
		const files = [...((e.currentTarget as HTMLInputElement).files ?? [])];
		for (const f of files) {
			try {
				const img = await upload(f);
				p!.images.push({ ...img, alt: img.alt || p!.title });
			} catch (x) {
				err = (x as Error).message;
			}
		}
	}
	function moveImage(i: number, d: -1 | 1) {
		const imgs = p!.images;
		const j = i + d;
		if (j < 0 || j >= imgs.length) return;
		[imgs[i], imgs[j]] = [imgs[j], imgs[i]];
	}

	async function save() {
		if (!p) return;
		if (p.images.some((i) => !i.alt.trim())) {
			err = 'Every image needs alt text.';
			return;
		}
		const badGtin = p.variants.find((v) => ['invalid', 'typing'].includes(gtinCheck(v.gtin ?? '').state));
		if (badGtin) {
			err = `${badGtin.sku}: ${gtinCheck(badGtin.gtin ?? '').message}`;
			return;
		}
		saving = true;
		err = null;
		saved = null;
		try {
			const body = { ...p, slug: p.slug || slugify(p.title) };
			const r = isNew ? await adm.post<{ id: string }>('/products', body) : await adm.put<{ id: string }>(`/products/${id}`, body);
			saved = 'Saved';
			if (isNew && r?.id) goto(`/admin/products/${r.id}`, { replaceState: true });
		} catch (x) {
			err = (x as Error).message;
		} finally {
			saving = false;
		}
	}

	async function remove() {
		if (!confirm('Archive this product? It will be hidden from the store.')) return;
		try {
			await adm.del(`/products/${id}`);
			goto('/admin/products');
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div>
			<p class="label"><a href="/admin/products">Products</a> / {isNew ? 'New' : (p?.slug ?? id)}</p>
			<h1>{p?.title || 'New Product'}</h1>
		</div>
		<div class="actions">
			{#if !isNew && p}<a class="btn ghost a-btn" href="/products/{p.slug}" target="_blank" rel="noopener">View</a>{/if}
			{#if !isNew}<button class="btn ghost a-btn" onclick={remove}>Archive</button>{/if}
			<button class="btn a-btn" onclick={save} disabled={saving || !p}>{saving ? 'Saving…' : 'Save'}</button>
		</div>
	</header>
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if saved}<p class="notice ok" role="status">{saved}</p>{/if}

	{#if p}
		<div class="a-grid">
			<div class="a-stack">
				<section class="a-card">
					<h2>Details</h2>
					<label class="field">
						<span>Title</span>
						<input
							bind:value={p.title}
							required
							oninput={() => {
								if (!slugTouched && p) p.slug = slugify(p.title);
							}}
						/>
					</label>
					<div class="a-row">
						<label class="field"><span>Subtitle<Info term="subtitle" /></span><input bind:value={p.subtitle} placeholder="UPF 50+ · Long Sleeve" /></label>
						<label class="field"><span>URL Slug<Info term="slug" /></span><input bind:value={p.slug} oninput={() => (slugTouched = true)} /></label>
					</div>
					<div class="field">
						<span>Description</span>
						<RichText bind:html={p.description_html} bind:json={p.description_json} placeholder="What it is, who it’s for, why it’s good." />
					</div>
				</section>

				<section class="a-card">
					<h2>Images<Info term="product_images" /></h2>
					<div class="imgs">
						{#each p.images as img, i (img.url + i)}
							<figure>
								<img src={img.url} alt="" width="160" height="200" />
								<input bind:value={img.alt} placeholder="Alt text (required)" class:missing={!img.alt.trim()} />
								{#if colourValues.length}
									<select
										class="imgcol"
										aria-label="Colour shown in this photo"
										value={img.colour ?? ''}
										onchange={(e) => (img.colour = e.currentTarget.value || null)}
									>
										<option value="">Any Colour</option>
										{#each colourValues as c (c)}<option value={c}>{c}</option>{/each}
										{#if img.colour && !colourValues.includes(img.colour)}<option value={img.colour}>{img.colour} (Removed)</option>{/if}
									</select>
								{/if}
								<div class="imgctl">
									<button type="button" onclick={() => moveImage(i, -1)} aria-label="Move left">←</button>
									<button type="button" onclick={() => moveImage(i, 1)} aria-label="Move right">→</button>
									<button type="button" onclick={() => p!.images.splice(i, 1)} aria-label="Remove">✕</button>
								</div>
								{#if i === 0}<span class="pill">Main</span>{:else if i === 1}<span class="pill">Hover</span>{/if}
							</figure>
						{/each}
						<label class="drop">
							<input type="file" accept="image/*" multiple hidden onchange={addImages} />
							<span class="label">+ Upload</span>
						</label>
					</div>
				</section>

				<section class="a-card">
					<h2>Options<Info term="option" /></h2>
					{#each p.options as o, i (i)}
						<div class="opt">
							<input class="input" bind:value={o.name} placeholder="Option (Size, Colour, Volume)" />
							<input
								class="input"
								value={o.values.join(', ')}
								onchange={(e) => {
									o.values = e.currentTarget.value.split(',').map((s) => s.trim()).filter(Boolean);
									regen();
								}}
								placeholder="Values, comma separated"
							/>
							<button type="button" class="btn ghost a-btn" onclick={() => (p!.options.splice(i, 1), regen())}>Remove</button>
						</div>
					{/each}
					<div><button type="button" class="btn ghost a-btn" onclick={() => p!.options.push({ name: '', values: [] })}>Add Option</button></div>
				</section>

				<section class="a-card">
					<h2>Variants · {p.variants.length}<Info term="variant" /></h2>
					<div class="bulk">
						<label class="field"><span>Set All Prices (AUD)</span><input inputmode="decimal" onchange={(e) => setAll('price_aud', e.currentTarget.value)} /></label>
						<label class="field"><span>Opening Stock (New Variants)</span><input inputmode="numeric" onchange={(e) => setAll('stock', e.currentTarget.value)} /></label>
					</div>
					<div class="scroll">
						<table class="a-table vt">
							<thead><tr><th>Variant</th><th>SKU<Info term="sku" /></th><th>Price AUD</th><th>Compare At<Info term="compare_at" /></th><th>Stock<Info term="stock_level" /></th><th>GTIN<Info term="gtin" /></th><th>FX<Info term="price_override" /></th></tr></thead>
							<tbody>
								{#each p.variants as v, i (key(v.options))}
									{@const g = gtinCheck(v.gtin ?? '')}
									<tr>
										<td>{Object.values(v.options).join(' / ') || 'Default'}</td>
										<td><input class="input sm mono" bind:value={v.sku} /></td>
										<td><input class="input sm mono" inputmode="decimal" value={toMajor(v.price_aud)} onchange={(e) => (v.price_aud = toMinor(e.currentTarget.value) ?? 0)} /></td>
										<td><input class="input sm mono" inputmode="decimal" value={toMajor(v.compare_at_aud)} onchange={(e) => (v.compare_at_aud = toMinor(e.currentTarget.value))} /></td>
										<td>
											{#if v.id}
												<span class="stock mono">{v.stock}</span>
												{#if canAdjust}<button type="button" class="link" onclick={() => openAdjust(v)} aria-expanded={adjusting === v.id}>Adjust</button>{/if}
											{:else}
												<input class="input sm mono" type="number" min="0" bind:value={v.stock} aria-label="Opening stock for {v.sku}" />
											{/if}
										</td>
										<td class="gtin">
											<input
												class="input sm mono"
												class:bad={g.state === 'invalid'}
												inputmode="numeric"
												placeholder="Optional"
												maxlength="18"
												aria-label="GTIN for {v.sku}"
												aria-invalid={g.state === 'invalid'}
												aria-describedby="gtin-{i}"
												bind:value={v.gtin}
											/>
											<span id="gtin-{i}" class="gmsg {g.state}" aria-live="polite">{g.message}</span>
										</td>
										<td>
											<button type="button" class="link" onclick={() => (expanded = expanded === i ? null : i)}>
												{Object.keys(v.prices).length ? `${Object.keys(v.prices).length} set` : 'Auto'}
											</button>
										</td>
									</tr>
									{#if v.id && adjusting === v.id}
										<tr class="fx">
											<td colspan="7">
												<div class="adj">
													<label class="field"><span>Change (±)</span><input class="mono" inputmode="numeric" placeholder="e.g. -2" bind:value={adjQty} /></label>
													<label class="field"><span>Reason</span>
														<select bind:value={adjReason}><option value="count">Stock Count</option><option value="damage">Damage</option><option value="adjust">Adjustment</option></select>
													</label>
													<label class="field grow"><span>Note</span><input bind:value={adjNote} placeholder="Required — e.g. Cycle count 28 Nov" /></label>
													<button type="button" class="btn a-btn" disabled={adjBusy} onclick={() => adjust(v)}>{adjBusy ? 'Saving…' : 'Apply'}</button>
												</div>
												<p class="hint">Applied immediately as a stock movement (not on Save). Current: {v.stock}{adjQty && Number(adjQty) ? ` → ${v.stock + Math.trunc(Number(adjQty))}` : ''}.</p>
												{#if adjErr}<p class="notice err" role="alert">{adjErr}</p>{/if}
											</td>
										</tr>
									{/if}
									{#if expanded === i}
										<tr class="fx">
											<td colspan="7">
												<p class="hint">Leave blank to auto-convert from AUD at the daily rate with nice rounding. IDR and TWD are whole units only.</p>
												<div class="fxgrid">
													{#each otherCurrencies as c (c)}
														<label class="field">
															<span>{c}</span>
															<input
																class="mono"
																inputmode="decimal"
																value={toMajor(v.prices[c], c)}
																onchange={(e) => {
																	const m = toMinor(e.currentTarget.value, c);
																	if (m == null) delete v.prices[c];
																	else v.prices[c] = m;
																}}
															/>
														</label>
													{/each}
												</div>
											</td>
										</tr>
									{/if}
								{/each}
							</tbody>
						</table>
					</div>
				</section>

				<section class="a-card">
					<h2>Specifications<Info term="specs" /></h2>
					{#each p.specs as s, i (i)}
						<div class="spec">
							<input class="input" bind:value={s.key} placeholder="Label (Fabric)" />
							<input class="input" bind:value={s.value} placeholder="Value (100% recycled polyester)" />
							<button type="button" class="btn ghost a-btn" aria-label="Remove row" onclick={() => p!.specs.splice(i, 1)}>✕</button>
						</div>
					{/each}
					<div><button type="button" class="btn ghost a-btn" onclick={() => p!.specs.push({ key: '', value: '' })}>Add Row</button></div>
				</section>
			</div>

			<div class="a-stack">
				<section class="a-card">
					<h2>Status<Info term="product_status" /></h2>
					<select class="input" bind:value={p.status}>
						<option value="draft">Draft</option>
						<option value="active">Active</option>
						<option value="archived">Archived</option>
					</select>
					<div class="feat"><label class="check"><input type="checkbox" bind:checked={p.featured} /> Featured (Southstar Pick)</label><Info term="featured" /></div>
				</section>
				<section class="a-card">
					<h2>Gender<Info term="gender" /></h2>
					<select class="input" bind:value={p.gender}>
						<option value={null}>Not Set</option>
						<option value="womens">Women</option>
						<option value="mens">Men</option>
						<option value="unisex">Unisex (Shows Under Men + Women)</option>
						<option value="kids">Kids</option>
					</select>
				</section>
				<section class="a-card">
					<h2>Collections<Info term="collection" /></h2>
					{#each allCollections as c (c.slug)}
						<label class="check">
							<input
								type="checkbox"
								checked={p.collections.includes(c.slug)}
								onchange={(e) => {
									if (e.currentTarget.checked) p!.collections.push(c.slug);
									else p!.collections = p!.collections.filter((x) => x !== c.slug);
								}}
							/>
							{c.title}
						</label>
					{:else}
						<p class="hint">No collections yet.</p>
					{/each}
				</section>
				<section class="a-card">
					<h2>Size Chart<Info term="size_chart" /></h2>
					<select class="input" bind:value={p.size_chart_id} aria-label="Size chart">
						<option value={null}>None</option>
						{#each charts as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
					</select>
					{#if p.size_chart}
						<p class="hint">This product has its own custom chart, which overrides the shared one.</p>
						<div><button type="button" class="btn ghost a-btn" onclick={() => (p!.size_chart = null)}>Remove Custom Chart</button></div>
					{/if}
					<p class="hint"><a href="/admin/size-charts">Manage Size Charts</a></p>
				</section>
				<section class="a-card">
					<h2>You May Also Like<Info term="related_products" /></h2>
					<p class="hint">Pinned first, in this order. Remaining slots fill from co-purchases, then the same collection. Out-of-stock picks are skipped.</p>
					{#if p.related_product_ids.length}
						<ol class="rel">
							{#each p.related_product_ids as rid, i (rid)}
								<li>
									<span>{titleOf(rid)}</span>
									<span class="relctl">
										<button type="button" onclick={() => moveRelated(i, -1)} aria-label="Move up">↑</button>
										<button type="button" onclick={() => moveRelated(i, 1)} aria-label="Move down">↓</button>
										<button type="button" onclick={() => p!.related_product_ids.splice(i, 1)} aria-label="Remove {titleOf(rid)}">✕</button>
									</span>
								</li>
							{/each}
						</ol>
					{/if}
					<select
						class="input"
						bind:value={addRelated}
						aria-label="Add related product"
						onchange={() => {
							if (addRelated && !p!.related_product_ids.includes(addRelated)) p!.related_product_ids.push(addRelated);
							addRelated = '';
						}}
					>
						<option value="">+ Add Product…</option>
						{#each allProducts.filter((x) => x.id !== id && !p!.related_product_ids.includes(x.id)) as x (x.id)}
							<option value={x.id}>{x.title}{x.status !== 'active' ? ` (${x.status})` : ''}</option>
						{/each}
					</select>
				</section>
				<SeoFields bind:seo={p.seo} fallbackTitle={p.title} />
				{#if !isNew}<History entityType="product" entityId={id} demo={data.demo} />{/if}
			</div>
		</div>
	{:else if !err}
		<p class="label">Loading…</p>
	{/if}
</div>

<style>
	.feat {
		display: flex;
		align-items: center;
	}
	.imgs {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
	}
	figure {
		margin: 0;
		width: 160px;
		display: grid;
		gap: 6px;
		position: relative;
	}
	figure img {
		width: 160px;
		height: 200px;
		object-fit: cover;
		background: var(--grey-1);
	}
	figure input {
		width: 100%;
		min-width: 0;
		height: 32px;
		font-size: 12px;
		border: 1px solid var(--grey-3);
		padding: 0 8px;
	}
	figure .imgcol {
		width: 100%;
		height: 32px;
		font-size: 12px;
		border: 1px solid var(--grey-3);
		padding: 0 6px;
		background: var(--white);
	}
	figure input.missing {
		border-color: var(--danger);
	}
	figure .pill {
		position: absolute;
		top: 6px;
		left: 6px;
		background: var(--white);
	}
	.imgctl {
		display: flex;
		gap: 4px;
	}
	.imgctl button {
		flex: 1;
		height: 26px;
		border: 1px solid var(--grey-3);
		background: var(--white);
		cursor: pointer;
	}
	.drop {
		width: 160px;
		height: 200px;
		border: 1px dashed var(--grey-2);
		display: grid;
		place-items: center;
		cursor: pointer;
	}
	.opt,
	.spec {
		display: grid;
		grid-template-columns: 1fr 2fr auto;
		gap: 8px;
		align-items: center;
	}
	.opt .input,
	.spec .input {
		height: 38px;
	}
	.bulk {
		display: flex;
		gap: 12px;
	}
	.bulk .field input {
		height: 36px;
	}
	.scroll {
		overflow-x: auto;
	}
	.vt td {
		padding-right: 6px;
	}
	.vt td.gtin {
		min-width: 150px;
	}
	.vt td.gtin .input {
		width: 100%;
	}
	.input.bad {
		border-color: var(--accent);
	}
	.gmsg {
		display: block;
		min-height: 14px;
		margin-top: 2px;
		font-size: 11px;
		line-height: 14px;
		color: var(--grey-2);
		font-variant-numeric: tabular-nums;
	}
	.gmsg.invalid {
		color: var(--accent);
	}
	.gmsg.valid {
		color: var(--ink);
	}
	.input.sm {
		height: 32px;
		padding: 0 8px;
		font-size: 12px;
		min-width: 80px;
	}
	.link {
		background: none;
		border: 0;
		text-decoration: underline;
		cursor: pointer;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
	}
	.fx td {
		background: var(--grey-1);
		padding: 12px;
	}
	.fxgrid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(100px, 1fr));
		gap: 8px;
	}
	.fxgrid input {
		height: 32px;
	}
	.hint {
		font-size: 12px;
		color: var(--grey-2);
		margin: 0 0 8px;
	}
	@media (max-width: 1000px) {
		:global(.a-grid) {
			grid-template-columns: 1fr !important;
		}
	}
	.stock {
		display: inline-block;
		min-width: 3ch;
		margin-right: 8px;
	}
	.adj {
		display: flex;
		gap: 12px;
		align-items: flex-end;
		flex-wrap: wrap;
	}
	.rel {
		margin: 0;
		padding: 0;
		list-style: none;
		display: grid;
		gap: 4px;
		counter-reset: rel;
	}
	.rel li {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 8px;
		padding: 6px 0;
		border-bottom: 1px solid var(--grey-3);
		font-size: 13px;
	}
	.relctl {
		display: flex;
		gap: 2px;
	}
	.relctl button {
		width: 26px;
		height: 26px;
		border: 1px solid var(--grey-3);
		background: var(--white);
		cursor: pointer;
	}
	.hint a {
		text-decoration: underline;
	}
	.adj .grow {
		flex: 1;
		min-width: 200px;
	}
</style>
