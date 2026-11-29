<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import Icon from '$lib/admin/Icon.svelte';
	import { adm, upload } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import type { Image } from '$lib/types';

	let { data } = $props();

	type Row = {
		collection_id: string;
		slug: string;
		title: string;
		label: string | null;
		image: Image | null;
		hero: Image | null;
		active: boolean;
		products: number;
	};
	type Coll = { id: string; slug: string; title: string; hero?: Image | null; products: number };

	let rows = $state<Row[]>([]);
	let colls = $state<Coll[]>([]);
	let err = $state<string | null>(null);
	let saved = $state<string>('');
	let busy = $state(false);
	let adding = $state('');

	const snapshot = () => JSON.stringify(rows.map((r) => [r.collection_id, r.label, r.image?.url ?? null, r.active]));
	const dirty = $derived(snapshot() !== saved);
	const unused = $derived(colls.filter((c) => !rows.some((r) => r.collection_id === c.id)));

	async function refresh() {
		try {
			const [s, c] = await Promise.all([
				load<{ items: Row[] }>('/shop-categories', data.demo),
				load<{ items: Coll[] }>('/collections', data.demo)
			]);
			rows = s.items;
			colls = c.items;
			saved = snapshot();
		} catch (e) {
			err = (e as Error).message;
		}
	}
	$effect(() => {
		refresh();
	});

	function add() {
		const c = colls.find((x) => x.id === adding);
		if (!c) return;
		rows.push({ collection_id: c.id, slug: c.slug, title: c.title, label: null, image: null, hero: c.hero ?? null, active: true, products: c.products });
		adding = '';
	}
	function move(i: number, d: -1 | 1) {
		const j = i + d;
		if (j < 0 || j >= rows.length) return;
		[rows[i], rows[j]] = [rows[j], rows[i]];
	}
	async function pick(r: Row, e: Event) {
		const input = e.currentTarget as HTMLInputElement;
		const f = input.files?.[0];
		input.value = '';
		if (!f) return;
		try {
			const img = await upload(f);
			r.image = { ...img, alt: img.alt || r.label || r.title };
		} catch (x) {
			err = (x as Error).message;
		}
	}
	async function save() {
		busy = true;
		err = null;
		try {
			const items = rows.map((r) => ({ collection_id: r.collection_id, label: r.label?.trim() || null, image: r.image, active: r.active }));
			const res = await adm.put<{ items: Row[] }>('/shop-categories', { items });
			rows = res.items;
			saved = snapshot();
		} catch (x) {
			err = (x as Error).message;
		} finally {
			busy = false;
		}
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Catalogue</p><h1>Shop Categories<Info term="shop_categories" /></h1></div>
		<div class="actions">
			<a class="btn ghost a-btn" href="/shop" target="_blank" rel="noopener">View Shop All</a>
			<button class="btn a-btn" onclick={save} disabled={!dirty || busy}>{busy ? 'Saving…' : 'Save Changes'}</button>
		</div>
	</header>
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}

	<p class="hint">Tiles across the top of Shop All, in this order. Each one filters Shop All to a collection — create a collection (e.g. “Jackets”) and add products to it first. Tiles with no active products are hidden on the shop.</p>

	<ol class="list">
		{#each rows as r, i (r.collection_id)}
			{@const img = r.image ?? r.hero}
			<li class="a-card row" class:off={!r.active}>
				<div class="order">
					<button type="button" class="ic" aria-label="Move {r.label || r.title} up" disabled={i === 0} onclick={() => move(i, -1)}><span class="up"><Icon name="chevron" size={14} /></span></button>
					<span class="n">{i + 1}</span>
					<button type="button" class="ic" aria-label="Move {r.label || r.title} down" disabled={i === rows.length - 1} onclick={() => move(i, 1)}><span class="dn"><Icon name="chevron" size={14} /></span></button>
				</div>
				<div class="thumb">
					{#if img}<img src={img.url} alt="" width={img.width} height={img.height} />{:else}<span>No Image</span>{/if}
				</div>
				<div class="fields">
					<div class="a-row">
						<label class="field lbl"><span>Label</span><input bind:value={r.label} maxlength="40" placeholder={r.title} /></label>
						<div class="field cl"><span>Collection</span><p class="coll"><a href="/admin/collections">{r.title}</a> · {r.products} {r.products === 1 ? 'product' : 'products'}{#if !r.products} <span class="pill">Hidden: No Products</span>{/if}</p></div>
					</div>
					<div class="btns">
						<label class="btn ghost a-btn file">{r.image ? 'Replace Image' : 'Upload Image'}<input type="file" accept="image/jpeg,image/png,image/webp" onchange={(e) => pick(r, e)} /></label>
						{#if r.image}<button type="button" class="btn ghost a-btn" onclick={() => (r.image = null)}>Use Collection Image</button>{/if}
						<label class="check"><input type="checkbox" bind:checked={r.active} /> Active</label>
						<button type="button" class="btn ghost a-btn rm" onclick={() => rows.splice(i, 1)}>Remove</button>
					</div>
				</div>
			</li>
		{:else}
			<li class="a-empty">No categories yet. Add one below.</li>
		{/each}
	</ol>

	{#if rows.length < 24}
		<div class="add">
			<label class="field"><span>Add Category</span>
				<select bind:value={adding}>
					<option value="">Choose a collection…</option>
					{#each unused as c (c.id)}<option value={c.id}>{c.title} ({c.products})</option>{/each}
				</select>
			</label>
			<button class="btn ghost a-btn" disabled={!adding} onclick={add}>Add</button>
		</div>
	{/if}
</div>

<style>
	.hint {
		margin: 0 0 20px;
		max-width: 70ch;
		font-size: 13px;
		color: var(--grey-2);
	}
	.list {
		list-style: none;
		margin: 0 0 24px;
		padding: 0;
		display: grid;
		gap: 12px;
		max-width: 960px;
	}
	.row {
		grid-template-columns: auto 96px minmax(0, 1fr);
		align-items: center;
		gap: 16px;
	}
	.row.off .thumb {
		opacity: 0.4;
	}
	.order {
		display: grid;
		justify-items: center;
		gap: 2px;
	}
	.ic {
		width: 28px;
		height: 28px;
		border: 1px solid var(--grey-3);
		background: var(--white);
		color: var(--ink);
		cursor: pointer;
		display: grid;
		place-items: center;
		padding: 0;
	}
	.up,
	.dn {
		display: block;
		transform: rotate(-90deg);
	}
	.dn {
		transform: rotate(90deg);
	}
	.ic:disabled {
		opacity: 0.3;
		cursor: default;
	}
	.n {
		font-size: 12px;
		font-variant-numeric: tabular-nums;
		color: var(--grey-2);
	}
	.thumb {
		width: 96px;
		aspect-ratio: 4 / 5;
		background: var(--grey-1);
		display: grid;
		place-items: center;
		overflow: hidden;
		font-size: 10px;
		color: var(--grey-2);
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}
	.thumb img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.fields {
		display: grid;
		gap: 12px;
		min-width: 0;
	}
	.coll {
		margin: 0;
		font-size: 14px;
		min-height: 36px;
		display: flex;
		align-items: center;
		gap: 6px;
		flex-wrap: wrap;
	}
	.coll a {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.btns {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
	}
	.file {
		position: relative;
		overflow: hidden;
	}
	.file input {
		position: absolute;
		inset: 0;
		opacity: 0;
		cursor: pointer;
	}
	.file:has(input:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.rm {
		margin-left: auto;
	}
	.add {
		display: flex;
		align-items: flex-end;
		gap: 8px;
		max-width: 520px;
	}
	.add .field {
		flex: 1;
	}
	/* Phones / portrait: thumb + collection + order on one line, then a full-width label, then actions. */
	@media (max-width: 720px), (orientation: portrait) and (max-width: 900px) {
		.row {
			grid-template-columns: 64px minmax(0, 1fr) auto;
			grid-template-areas:
				'thumb cl order'
				'lbl lbl lbl'
				'btns btns btns';
			align-items: center;
			gap: 14px 12px;
			padding: 16px;
		}
		.fields,
		.fields > .a-row {
			display: contents;
		}
		.thumb {
			grid-area: thumb;
			width: 64px;
		}
		.cl {
			grid-area: cl;
			align-self: center;
		}
		.cl .coll {
			min-height: 0;
			line-height: 1.4;
		}
		.lbl {
			grid-area: lbl;
		}
		.btns {
			grid-area: btns;
			padding-top: 12px;
			border-top: 1px solid var(--grey-3);
		}
		.order {
			grid-area: order;
			grid-auto-flow: row;
			align-self: center;
			gap: 4px;
		}
		.ic {
			width: 36px;
			height: 32px;
		}
		.check {
			margin-right: auto;
		}
		.add {
			max-width: none;
		}
	}
</style>
