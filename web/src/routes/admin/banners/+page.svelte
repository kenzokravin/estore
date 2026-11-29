<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import Icon from '$lib/admin/Icon.svelte';
	import AnnouncementBars from '$lib/components/AnnouncementBars.svelte';
	import { adm } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { ApiFail } from '$lib/client';

	let { data } = $props();

	type Row = { key: number; message: string; link: string | null; bg: string; animate: boolean; active: boolean };
	type Saved = Omit<Row, 'key'> & { id: string };

	const MAX = 6;
	const SWATCHES = [
		{ hex: '#0A0A0A', name: 'Ink' },
		{ hex: '#FF4F1F', name: 'Accent' },
		{ hex: '#1D3C55', name: 'Deep Water' },
		{ hex: '#F2F2F0', name: 'Light Grey' }
	];

	const HEX = /^#[0-9A-F]{6}$/i;
	const isCustom = (bg: string) => !SWATCHES.some((s) => s.hex === bg.toUpperCase());
	let hexDraft = $state<Record<number, string>>({});
	let rows = $state<Row[]>([]);
	let err = $state<string | null>(null);
	let saved = $state('');
	let busy = $state(false);
	let okAt = $state<number | null>(null);
	let nextKey = 0;

	const snapshot = () => JSON.stringify(rows.map(({ key: _, ...r }) => r));
	const dirty = $derived(snapshot() !== saved);

	function take(items: Saved[]) {
		rows = items.map((i) => ({ key: nextKey++, message: i.message, link: i.link, bg: i.bg, animate: i.animate, active: i.active }));
		saved = snapshot();
	}
	$effect(() => {
		load<{ items: Saved[] }>('/banners', data.demo)
			.then((r) => take(r.items))
			.catch((e) => (err = (e as Error).message));
	});

	function add() {
		rows.push({ key: nextKey++, message: '', link: null, bg: '#0A0A0A', animate: false, active: true });
	}
	function move(i: number, d: -1 | 1) {
		const j = i + d;
		if (j < 0 || j >= rows.length) return;
		[rows[i], rows[j]] = [rows[j], rows[i]];
	}
	async function save() {
		busy = true;
		err = null;
		try {
			const items = rows.map((r) => ({ message: r.message.trim(), link: r.link?.trim() || null, bg: r.bg, animate: r.animate, active: r.active }));
			take((await adm.put<{ items: Saved[] }>('/banners', { items })).items);
			okAt = Date.now();
		} catch (x) {
			okAt = null;
			// Make the common local-dev failures self-explanatory instead of a bare status.
			if (data.demo) err = 'Demo mode: the API is unreachable, so nothing was saved.';
			else if (x instanceof ApiFail && x.status === 403 && x.code !== 'step_up_required')
				err = `Not saved (403). The API only accepts changes from its configured site address; open the admin at that address (e.g. http://localhost:5173), not ${location.origin}.`;
			else if (x instanceof ApiFail && x.status === 404) err = 'Not saved: the API has no banners endpoint yet. Restart the API so migration 0025 and the new routes load.';
			else err = `Not saved: ${(x as Error).message}`;
		} finally {
			busy = false;
		}
	}
	const valid = $derived(rows.every((r) => r.message.trim().length > 0));
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Sales &amp; Marketing</p><h1>Banners<Info term="announcement_bars" /></h1></div>
		<div class="actions">
			<a class="btn ghost a-btn" href="/" target="_blank" rel="noopener">View Site</a>
			<button class="btn a-btn" onclick={save} disabled={!dirty || !valid || busy}>{busy ? 'Saving…' : 'Save Changes'}</button>
		</div>
	</header>
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if okAt && !dirty}<p class="notice ok" role="status">Saved. Live on the site now; reload any open shop tab to see it.</p>{/if}

	<p class="hint">Thin strips above the site header, shown top to bottom in this order on every shop page. Inactive banners are kept but hidden. Changes go live as soon as you save.</p>

	<ol class="list">
		{#each rows as r, i (r.key)}
			<li class="a-card bar" class:off={!r.active}>
				<div class="top">
					<span class="label">Banner {i + 1}{#if !r.active} · Hidden{/if}</span>
					<div class="order">
						<button type="button" class="ic" aria-label="Move banner {i + 1} up" disabled={i === 0} onclick={() => move(i, -1)}><span class="up"><Icon name="chevron" size={14} /></span></button>
						<button type="button" class="ic" aria-label="Move banner {i + 1} down" disabled={i === rows.length - 1} onclick={() => move(i, 1)}><span class="dn"><Icon name="chevron" size={14} /></span></button>
					</div>
				</div>

				<div class="preview" aria-label="Preview">
					<AnnouncementBars bars={[{ id: String(r.key), message: r.message.trim() || 'Your message here', link: null, bg: r.bg, animate: r.animate }]} />
				</div>

				<label class="field"><span>Message <em class="count">{r.message.length}/160</em></span>
					<input bind:value={r.message} maxlength="160" required placeholder="Free shipping on AU orders over $150" />
				</label>
				<label class="field"><span>Link (Optional)</span>
					<input bind:value={r.link} maxlength="500" placeholder="/sale or https://…" inputmode="url" />
				</label>

				<div class="field">
					<span>Background</span>
					<div class="swatches">
						{#each SWATCHES as s (s.hex)}
							<button type="button" class="sw" class:on={r.bg.toUpperCase() === s.hex} style="--c: {s.hex}" aria-label={s.name} aria-pressed={r.bg.toUpperCase() === s.hex} title={s.name} onclick={() => (r.bg = s.hex)}></button>
						{/each}
						<label class="sw wheel" class:on={isCustom(r.bg)} title="Custom colour" style="--c: {r.bg}">
							<input type="color" value={r.bg} oninput={(e) => (r.bg = e.currentTarget.value.toUpperCase())} aria-label="Pick a custom background colour" />
							<span class="dot" aria-hidden="true"></span>
						</label>
						<label class="hexin">
							<span class="visually-hidden">Hex colour</span>
							<input
								value={r.bg.toUpperCase()}
								maxlength="7"
								spellcheck="false"
								autocomplete="off"
								class:bad={!HEX.test(hexDraft[r.key] ?? r.bg)}
								oninput={(e) => {
									let v = e.currentTarget.value.trim().toUpperCase();
									if (v && !v.startsWith('#')) v = '#' + v;
									hexDraft[r.key] = v;
									if (HEX.test(v)) r.bg = v;
								}}
								onblur={(e) => {
									delete hexDraft[r.key];
									e.currentTarget.value = r.bg.toUpperCase();
								}}
							/>
						</label>
					</div>
				</div>

				<div class="btns">
					<label class="check"><input type="checkbox" bind:checked={r.animate} /> Scroll Left To Right</label>
					<label class="check"><input type="checkbox" bind:checked={r.active} /> Active</label>
					<button type="button" class="btn ghost a-btn rm" onclick={() => rows.splice(i, 1)}>Remove</button>
				</div>
			</li>
		{:else}
			<li class="a-empty">No banners yet.</li>
		{/each}
	</ol>

	{#if rows.length < MAX}
		<button class="btn ghost a-btn" onclick={add}>Add Banner</button>
	{:else}
		<p class="hint">Up to {MAX} banners.</p>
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
		margin: 0 0 20px;
		padding: 0;
		display: grid;
		gap: 12px;
		max-width: 860px;
	}
	.bar {
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
	}
	.top,
	.preview,
	.btns {
		grid-column: 1 / -1;
	}
	.top {
		display: flex;
		justify-content: space-between;
		align-items: center;
	}
	.bar.off .preview {
		opacity: 0.45;
	}
	.preview {
		border: 1px solid var(--grey-3);
		overflow: hidden;
	}
	.count {
		font-style: normal;
		color: var(--grey-2);
		margin-left: 6px;
	}
	.order {
		display: flex;
		gap: 4px;
	}
	.ic {
		width: 32px;
		height: 32px;
		border: 1px solid var(--grey-3);
		background: var(--white);
		color: var(--ink);
		cursor: pointer;
		display: grid;
		place-items: center;
		padding: 0;
	}
	.ic:disabled {
		opacity: 0.3;
		cursor: default;
	}
	.up,
	.dn {
		display: block;
		transform: rotate(-90deg);
	}
	.dn {
		transform: rotate(90deg);
	}
	.swatches {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		min-height: 40px;
	}
	.sw {
		width: 32px;
		height: 32px;
		border: 1px solid var(--grey-3);
		background: var(--c);
		cursor: pointer;
		padding: 0;
	}
	.sw.on {
		outline: 2px solid var(--ink);
		outline-offset: 2px;
	}
	/* Custom: a colour-wheel swatch (opens the system picker) showing the current colour in its centre,
	   plus an editable hex field for exact brand colours. */
	.wheel {
		position: relative;
		display: grid;
		place-items: center;
		border-radius: 50%;
		border: 0;
		background: conic-gradient(#ff4f1f, #ffd21f, #3ccf6e, #1fb5ff, #5b4bff, #e33fd0, #ff4f1f);
	}
	.wheel input {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		opacity: 0;
		cursor: pointer;
		padding: 0;
		border: 0;
	}
	.wheel .dot {
		width: 16px;
		height: 16px;
		border-radius: 50%;
		background: var(--c);
		box-shadow: 0 0 0 2px var(--white);
		pointer-events: none;
	}
	.wheel:has(input:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.hexin input {
		width: 92px;
		height: 32px;
		padding: 0 8px;
		border: 1px solid var(--grey-3);
		font-family: var(--font-body);
		font-size: 12px;
		font-variant-numeric: tabular-nums;
		letter-spacing: 0.06em;
	}
	.hexin input.bad {
		border-color: var(--accent);
	}
	.btns {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px 20px;
		padding-top: 12px;
		border-top: 1px solid var(--grey-3);
	}
	.rm {
		margin-left: auto;
	}
	@media (max-width: 720px), (orientation: portrait) and (max-width: 900px) {
		.bar {
			grid-template-columns: minmax(0, 1fr);
			padding: 16px;
		}
	}
</style>
