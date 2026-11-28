<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { adm, qs } from '$lib/admin/api';
	import { ApiFail } from '$lib/client';
	import { load, loadPost } from '$lib/admin/mock';
	import { aud, cents, dollars, dt, isoToSyd, sydToIso, sydZone } from '$lib/admin/fmt';
	import { canWrite } from '$lib/admin/roles';
	import Tabs from '$lib/admin/Tabs.svelte';
	import History from '$lib/admin/History.svelte';
	import LossTable from '$lib/admin/sales/LossTable.svelte';
	import SmartPicks from '$lib/admin/sales/SmartPicks.svelte';
	import SaleConfirm from '$lib/admin/sales/SaleConfirm.svelte';
	import SaleReport from '$lib/admin/sales/SaleReport.svelte';
	import { TEMPLATES, describe, type LossCheck, type Sale, type Target, type TargetType } from '$lib/admin/sales/types';

	let { data } = $props();

	const id = $derived(page.params.id ?? 'new');
	const isNew = $derived(id === 'new');
	const blank = (): Sale => ({
		name: '',
		status: 'draft',
		type: 'percent',
		value: 20,
		targets: [{ type: 'all', id: null, label: 'Everything' }],
		exclude_variant_ids: [],
		block_codes: true,
		starts_at: null,
		ends_at: null,
		banner_text: null,
		template: false
	});

	let s = $state<Sale | null>(null);
	let check = $state<LossCheck | null>(null);
	let checking = $state(false);
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let busy = $state(false);
	let step = $state<'edit' | 'confirm'>('edit');
	let tab = $state('setup');
	let scope = $state<TargetType | 'smart'>('all');
	let ending = $state(false);
	let collections = $state<{ id: string; title: string }[]>([]);
	let products = $state<{ id: string; title: string }[]>([]);
	let vq = $state('');
	let variants = $state<{ variant_id: string; sku: string; label: string; product_title: string }[]>([]);

	const editable = $derived(!!s && (s.status === 'draft' || s.status === 'scheduled') && canWrite(data.me?.role, 'sales'));

	$effect(() => {
		const cur = id;
		untrack(() => {
			err = null;
			step = 'edit';
			if (cur === 'new') {
				s = blank();
				scope = 'all';
			} else
				load<Sale>(`/sales/${cur}`, data.demo)
					.then((r) => {
						s = { ...blank(), ...r, exclude_variant_ids: r.exclude_variant_ids ?? [] };
						scope = r.targets[0]?.type ?? 'all';
						tab = r.status === 'live' || r.status === 'ended' ? 'report' : 'setup';
						if (page.url.searchParams.get('review') === '1') tab = 'setup';
					})
					.catch((e) => (err = e.message));
			load<{ items: { id: string; title: string }[] }>('/collections', data.demo).then((r) => (collections = r.items)).catch(() => {});
			load<{ items: { id: string; title: string }[] }>('/products', data.demo).then((r) => (products = r.items)).catch(() => {});
		});
	});

	$effect(() => {
		const q = vq;
		if (scope !== 'variant') return;
		load<{ items: typeof variants }>(`/variants${qs({ q })}`, data.demo).then((r) => (variants = r.items)).catch(() => {});
	});

	// Re-run the loss check whenever pricing or scope changes (debounced).
	$effect(() => {
		if (!s) return;
		const body = JSON.stringify({ type: s.type, value: s.value, targets: s.targets, block_codes: s.block_codes, exclude_variant_ids: s.exclude_variant_ids });
		const t = setTimeout(() => {
			checking = true;
			loadPost<LossCheck>('/sales/preview', JSON.parse(body), data.demo)
				.then((r) => {
					check = r;
					if (page.url.searchParams.get('review') === '1' && step === 'edit') step = 'confirm';
				})
				.catch((e) => (err = e.message))
				.finally(() => (checking = false));
		}, 250);
		return () => clearTimeout(t);
	});

	function setScope(v: TargetType | 'smart') {
		scope = v;
		if (!s) return;
		if (v === 'all') s.targets = [{ type: 'all', id: null, label: 'Everything' }];
		else s.targets = s.targets.filter((t) => t.type === v || (v === 'smart' && t.type === 'variant'));
	}
	const has = (type: TargetType, tid: string) => !!s?.targets.some((t) => t.type === type && t.id === tid);
	function tog(type: TargetType, tid: string, label: string, on: boolean) {
		if (!s) return;
		s.targets = on ? [...s.targets.filter((t) => t.type !== 'all'), { type, id: tid, label }] : s.targets.filter((t) => !(t.type === type && t.id === tid));
	}
	function applyTemplate(key: string) {
		const t = TEMPLATES.find((x) => x.key === key);
		if (!t || !s) return;
		s = { ...s, ...t.sale, exclude_variant_ids: [] } as Sale;
		scope = s.targets[0]?.type ?? 'smart';
	}

	function validate(): string | null {
		if (!s) return 'Nothing to save';
		if (!s.name.trim()) return 'Name is required.';
		if (s.type === 'percent' && (s.value < 1 || s.value > 90)) return 'Percent must be 1–90.';
		if (s.type !== 'percent' && s.value <= 0) return 'Amount must be above zero.';
		if (!s.targets.length) return 'Choose what the sale applies to.';
		if (s.starts_at && s.ends_at && s.ends_at <= s.starts_at) return 'End must be after start.';
		return null;
	}

	async function save(): Promise<string | null> {
		const v = validate();
		if (v) {
			err = v;
			return null;
		}
		err = null;
		try {
			if (isNew) {
				const r = await adm.post<{ id: string }>('/sales', s);
				goto(`/admin/sales/${r.id}`, { replaceState: true, noScroll: true });
				return r.id;
			}
			const wasScheduled = s!.status === 'scheduled';
			await adm.put(`/sales/${id}`, s);
			// API drops an edited scheduled sale back to draft so the loss check is re-confirmed.
			if (wasScheduled) s!.status = 'draft';
			return id;
		} catch (x) {
			err = x instanceof ApiFail && x.status === 409 ? 'This sale is live — end the sale to edit it.' : (x as Error).message;
			return null;
		}
	}

	async function saveDraft() {
		busy = true;
		if (await save()) msg = 'Draft saved';
		busy = false;
	}

	function review() {
		const v = validate();
		if (v) {
			err = v;
			return;
		}
		err = null;
		step = 'confirm';
		scrollTo({ top: 0 });
	}

	async function goLive(confirmLoss: string | null) {
		busy = true;
		const sid = await save();
		if (sid) {
			try {
				const r = await adm.post<Sale>(`/sales/${sid}/go-live`, { confirm_loss: confirmLoss });
				s = { ...s!, ...r };
				msg = r.status === 'scheduled' ? `Scheduled — starts ${dt(r.starts_at)}` : 'Sale is live';
				step = 'edit';
				tab = 'report';
			} catch (x) {
				err = (x as Error).message;
			}
		}
		busy = false;
	}

	async function endNow() {
		busy = true;
		try {
			const r = await adm.post<Sale>(`/sales/${id}/end`, {});
			s = { ...s!, ...r };
			msg = 'Sale ended — prices restored.';
		} catch (x) {
			err = (x as Error).message;
		}
		ending = false;
		busy = false;
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div>
			<p class="label"><a href="/admin/sales">Sales</a> / {isNew ? 'New' : (s?.name ?? id)}</p>
			<h1>{s?.name || 'New Sale'}</h1>
		</div>
		{#if s}
			<div class="actions">
				<span class="pill {s.status}">{s.status}</span>
				{#if s.status === 'live' && canWrite(data.me?.role, 'sales')}<button class="btn a-btn danger" onclick={() => (ending = true)}>End Now</button>{/if}
				{#if editable && step === 'edit'}
					<button class="btn ghost a-btn" onclick={saveDraft} disabled={busy}>Save Draft</button>
					<button class="btn a-btn" onclick={review} disabled={busy || !check}>Review &amp; Go Live</button>
				{/if}
			</div>
		{/if}
	</header>
	{#if s?.status === 'scheduled' && step === 'edit'}<p class="notice" role="status">This sale is scheduled. Saving any change moves it back to <strong>Draft</strong> — you’ll need to review and confirm again.</p>{/if}
	{#if s?.status === 'live'}<p class="notice">This sale is live and locked. End the sale to change it.</p>{/if}
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if msg}<p class="notice ok" role="status">{msg}</p>{/if}

	{#if s && step === 'confirm' && check}
		<SaleConfirm sale={s} {check} {busy} onback={() => (step = 'edit')} onconfirm={goLive} />
	{:else if s}
		{#if !isNew}
			<Tabs tabs={[{ id: 'setup', label: 'Setup' }, { id: 'report', label: 'Report' }, { id: 'history', label: 'History' }]} bind:value={tab} />
		{/if}

		{#if tab === 'report' && !isNew}
			{#if s.status === 'draft'}<p class="a-empty">Report appears once the sale has gone live.</p>{:else}<SaleReport id={id} demo={data.demo} />{/if}
		{:else if tab === 'history' && !isNew}
			<History entityType="sale" entityId={id} demo={data.demo} />
		{:else}
			<fieldset class="wrapfs" disabled={!editable}>
				{#if isNew}
					<section class="a-card tpl">
						<h2>Start From A Template</h2>
						<div class="row">
							{#each TEMPLATES as t (t.key)}<button type="button" class="btn ghost a-btn" onclick={() => applyTemplate(t.key)}>{t.name}</button>{/each}
						</div>
					</section>
				{/if}

				<div class="a-grid">
					<div class="a-stack">
						<section class="a-card">
							<h2>Sale</h2>
							<label class="field"><span>Name (internal)</span><input bind:value={s.name} placeholder="Black Friday" /></label>
							<div class="seg" role="radiogroup" aria-label="Discount type">
								{#each [['percent', '% Off'], ['fixed', '$ Off'], ['set_price', 'Set Price']] as [v, l] (v)}
									<label class:on={s.type === v}><input type="radio" bind:group={s.type} value={v} /> {l}</label>
								{/each}
							</div>
							{#if s.type === 'percent'}
								<label class="field"><span>Percent Off</span><input type="number" min="1" max="90" bind:value={s.value} /></label>
							{:else}
								<label class="field">
									<span>{s.type === 'fixed' ? 'Amount Off (AUD)' : 'Sale Price (AUD)'}</span>
									<input inputmode="decimal" value={dollars(s.value)} onchange={(e) => (s!.value = cents(e.currentTarget.value) ?? 0)} />
								</label>
							{/if}
							<p class="hint">Other currencies use their override price or FX, then the same reduction, nice-rounded.</p>
						</section>

						<section class="a-card">
							<h2>Applies To</h2>
							<div class="chips" style="margin:0">
								{#each [['all', 'Everything'], ['collection', 'Collections'], ['product', 'Products'], ['variant', 'Variants'], ['smart', 'Smart Picks']] as [v, l] (v)}
									<button type="button" class:on={scope === v} onclick={() => setScope(v as TargetType | 'smart')}>{l}</button>
								{/each}
							</div>
							{#if scope === 'collection'}
								<div class="picks">
									{#each collections as c (c.id)}<label class="check"><input type="checkbox" checked={has('collection', c.id)} onchange={(e) => tog('collection', c.id, c.title, e.currentTarget.checked)} /> {c.title}</label>{/each}
								</div>
							{:else if scope === 'product'}
								<div class="picks">
									{#each products as p (p.id)}<label class="check"><input type="checkbox" checked={has('product', p.id)} onchange={(e) => tog('product', p.id, p.title, e.currentTarget.checked)} /> {p.title}</label>{/each}
								</div>
							{:else if scope === 'variant'}
								<input class="input" placeholder="Search SKU or product" bind:value={vq} />
								<div class="picks">
									{#each variants as v (v.variant_id)}
										<label class="check"><input type="checkbox" checked={has('variant', v.variant_id)} onchange={(e) => tog('variant', v.variant_id, `${v.product_title} — ${v.label}`, e.currentTarget.checked)} /> {v.product_title} — {v.label} <span class="mono label">{v.sku}</span></label>
									{/each}
								</div>
							{:else if scope === 'smart'}
								<SmartPicks demo={data.demo} bind:targets={s.targets} />
							{/if}
							{#if scope !== 'all'}<p class="hint">{s.targets.length} target{s.targets.length === 1 ? '' : 's'} selected.</p>{/if}
						</section>
					</div>

					<div class="a-stack">
						<section class="a-card">
							<h2>Schedule ({sydZone(s.starts_at)})</h2>
							<label class="field"><span>Starts (Sydney) — blank = on confirm</span><input type="datetime-local" value={isoToSyd(s.starts_at)} onchange={(e) => (s!.starts_at = sydToIso(e.currentTarget.value))} /></label>
							<label class="field"><span>Ends (Sydney) — blank = manual</span><input type="datetime-local" value={isoToSyd(s.ends_at)} onchange={(e) => (s!.ends_at = sydToIso(e.currentTarget.value))} /></label>
						</section>
						<section class="a-card">
							<h2>Codes<Info term="block_codes" /></h2>
							<label class="check"><input type="checkbox" bind:checked={s.block_codes} /> Block all discount codes during this sale</label>
							<p class="hint">{s.block_codes ? 'Checkout rejects every code while this sale applies.' : 'Codes still work unless they have “exclude sale items”. Loss check includes the worst case.'}</p>
						</section>
						<section class="a-card">
							<h2>Site Banner</h2>
							<label class="field"><span>Banner Text (optional)</span><input value={s.banner_text ?? ''} oninput={(e) => (s!.banner_text = e.currentTarget.value || null)} placeholder="Black Friday — 20% Off Everything" /></label>
							{#if s.banner_text}<div class="bn">{s.banner_text} <u>Shop The Sale</u></div>{/if}
						</section>
						<section class="a-card">
							<h2>Summary</h2>
							<p class="mono">{describe(s, aud)}</p>
							{#if check}
								<p class="sum">
									<span>{check.summary.variants - s.exclude_variant_ids.length} variants</span>
									<span class="flag loss">{check.variants.filter((r) => r.flag === 'loss' && !s!.exclude_variant_ids.includes(r.variant_id)).length} loss</span>
									<span class="flag thin">{check.variants.filter((r) => r.flag === 'thin' && !s!.exclude_variant_ids.includes(r.variant_id)).length} thin</span>
								</p>
							{/if}
						</section>
					</div>
				</div>
			</fieldset>

			<section class="a-card" style="margin-top:20px">
				<h2>Loss Check<Info term="loss_check" /> {checking ? '· Updating…' : ''}</h2>
				{#if check}<LossTable rows={check.variants} bind:excluded={s.exclude_variant_ids} readonly={!editable} />{:else}<p class="label">Calculating…</p>{/if}
			</section>
		{/if}
	{/if}
</div>

{#if ending}
	<div class="a-modal-scrim" onclick={() => (ending = false)} role="presentation"></div>
	<div class="a-modal" role="dialog" aria-modal="true" aria-labelledby="end-t">
		<h2 id="end-t">End “{s?.name}” Now?</h2>
		<p>Prices return to normal immediately, the SALE tab and banner disappear, and the agent catalog updates. This is audited and can’t be undone — you’d need a new sale.</p>
		<div class="row"><button class="btn ghost" onclick={() => (ending = false)}>Cancel</button><button class="btn danger" onclick={endNow} disabled={busy}>End Sale</button></div>
	</div>
{/if}

<style>
	.wrapfs {
		border: 0;
		margin: 0;
		padding: 0;
		min-width: 0;
	}
	.tpl {
		margin-bottom: 20px;
	}
	.row {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
		justify-content: space-between;
	}
	.tpl .row {
		justify-content: flex-start;
	}
	.seg {
		display: flex;
		gap: 4px;
	}
	.seg label {
		flex: 1;
		position: relative;
		height: 40px;
		display: grid;
		place-items: center;
		border: 1px solid var(--grey-3);
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		cursor: pointer;
	}
	.seg label.on {
		background: var(--ink);
		color: var(--white);
		border-color: var(--ink);
	}
	.seg input {
		position: absolute;
		opacity: 0;
		pointer-events: none;
	}
	.picks {
		display: grid;
		gap: 8px;
		max-height: 280px;
		overflow-y: auto;
	}
	.hint {
		font-size: 12px;
		color: var(--grey-2);
		margin: 0;
	}
	.bn {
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
	.sum {
		display: flex;
		gap: 8px;
		align-items: center;
		margin: 0;
		font-size: 13px;
	}
	.btn.danger {
		--bg: var(--danger);
		border-color: var(--danger);
	}
</style>
