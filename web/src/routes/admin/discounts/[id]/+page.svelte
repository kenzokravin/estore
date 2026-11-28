<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { adm } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import History from '$lib/admin/History.svelte';

	let { data } = $props();

	type DiscountIn = {
		id?: string;
		code: string;
		kind: 'percent' | 'fixed' | 'free_shipping';
		value: number; // percent (1-100) or AUD cents
		min_spend_aud: number | null;
		starts_at: string | null;
		ends_at: string | null;
		usage_limit: number | null;
		per_customer_limit: number | null;
		scope: 'all' | 'products' | 'collections';
		product_ids: string[];
		collection_ids: string[];
		first_order_only: boolean;
		exclude_sale: boolean;
		active: boolean;
		uses?: number;
		source?: string;
	};

	const id = $derived(page.params.id ?? 'new');
	const isNew = $derived(id === 'new');
	let d = $state<DiscountIn | null>(null);
	let products = $state<{ id: string; title: string }[]>([]);
	let collections = $state<{ id: string; slug: string; title: string }[]>([]);
	let err = $state<string | null>(null);
	let saved = $state(false);

	$effect(() => {
		const cur = id;
		untrack(() => {
			if (cur === 'new') {
				d = { code: '', kind: 'percent', value: 10, min_spend_aud: null, starts_at: null, ends_at: null, usage_limit: null, per_customer_limit: 1, scope: 'all', product_ids: [], collection_ids: [], first_order_only: false, exclude_sale: false, active: true };
			} else {
				load<DiscountIn>(`/discounts/${cur}`, data.demo)
					.then((r) => (d = r))
					.catch((e) => (err = e.message));
			}
			load<{ items: { id: string; title: string }[] }>('/products', data.demo).then((r) => (products = r.items)).catch(() => {});
			load<{ items: { id: string; slug: string; title: string }[] }>('/collections', data.demo).then((r) => (collections = r.items)).catch(() => {});
		});
	});

	const toDate = (iso: string | null) => (iso ? iso.slice(0, 10) : '');
	const fromDate = (v: string, end = false) => (v ? new Date(`${v}T${end ? '23:59:59' : '00:00:00'}+10:00`).toISOString() : null);
	const cents = (v: string) => (v.trim() === '' ? null : Math.round(Number(v) * 100));
	const dollars = (c: number | null) => (c == null ? '' : (c / 100).toFixed(2));

	function genCode() {
		const a = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';
		d!.code = Array.from({ length: 8 }, () => a[Math.floor(Math.random() * a.length)]).join('');
	}

	function toggle(list: string[], v: string, on: boolean) {
		return on ? [...new Set([...list, v])] : list.filter((x) => x !== v);
	}

	async function save(e: SubmitEvent) {
		e.preventDefault();
		if (!d) return;
		err = null;
		saved = false;
		if (d.kind === 'percent' && (d.value < 1 || d.value > 100)) {
			err = 'Percent must be 1–100.';
			return;
		}
		if (d.starts_at && d.ends_at && d.ends_at < d.starts_at) {
			err = 'End date is before start date.';
			return;
		}
		try {
			const body = { ...d, code: d.code.trim().toUpperCase() };
			const r = isNew ? await adm.post<{ id: string }>('/discounts', body) : await adm.put<{ id: string }>(`/discounts/${id}`, body);
			saved = true;
			if (isNew && r?.id) goto(`/admin/discounts/${r.id}`, { replaceState: true });
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label"><a href="/admin/discounts">Discount Codes</a> / {isNew ? 'New' : d?.code}</p><h1>{d?.code || 'New Code'}</h1></div>
		{#if d?.uses != null}<p class="label">{d.uses} uses</p>{/if}
	</header>
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if saved}<p class="notice ok">Saved</p>{/if}

	{#if d}
		<form class="a-grid" onsubmit={save}>
			<div class="a-stack">
				<section class="a-card">
					<h2>Code</h2>
					<div class="code">
						<input class="input mono" required bind:value={d.code} placeholder="SUMMER15" style="text-transform:uppercase" />
						<button type="button" class="btn ghost a-btn" onclick={genCode}>Generate</button>
					</div>
					<label class="check"><input type="checkbox" bind:checked={d.active} /> Active</label>
				</section>

				<section class="a-card">
					<h2>Discount</h2>
					<div class="seg" role="radiogroup">
						<label class:on={d.kind === 'percent'}><input type="radio" bind:group={d.kind} value="percent" /> % Off</label>
						<label class:on={d.kind === 'fixed'}><input type="radio" bind:group={d.kind} value="fixed" /> $ Off</label>
						<label class:on={d.kind === 'free_shipping'}><input type="radio" bind:group={d.kind} value="free_shipping" /> Free Shipping</label>
					</div>
					{#if d.kind === 'percent'}
						<label class="field"><span>Percent</span><input type="number" min="1" max="100" bind:value={d.value} /></label>
					{:else if d.kind === 'fixed'}
						<label class="field"><span>Amount (AUD)</span><input inputmode="decimal" value={dollars(d.value)} onchange={(e) => (d!.value = cents(e.currentTarget.value) ?? 0)} /></label>
					{/if}
				</section>

				<section class="a-card">
					<h2>Conditions</h2>
					<label class="field">
						<span>Minimum Spend (AUD, optional)</span>
						<input inputmode="decimal" value={dollars(d.min_spend_aud)} onchange={(e) => (d!.min_spend_aud = cents(e.currentTarget.value))} />
					</label>
					<div class="a-row">
						<label class="field"><span>Starts</span><input type="date" value={toDate(d.starts_at)} onchange={(e) => (d!.starts_at = fromDate(e.currentTarget.value))} /></label>
						<label class="field"><span>Ends</span><input type="date" value={toDate(d.ends_at)} onchange={(e) => (d!.ends_at = fromDate(e.currentTarget.value, true))} /></label>
					</div>
					<div class="a-row">
						<label class="field">
							<span>Total Usage Limit</span>
							<input type="number" min="1" placeholder="Unlimited" value={d.usage_limit ?? ''} onchange={(e) => (d!.usage_limit = e.currentTarget.value ? Number(e.currentTarget.value) : null)} />
						</label>
						<label class="field">
							<span>Per Customer Limit</span>
							<input type="number" min="1" placeholder="Unlimited" value={d.per_customer_limit ?? ''} onchange={(e) => (d!.per_customer_limit = e.currentTarget.value ? Number(e.currentTarget.value) : null)} />
						</label>
					</div>
					<label class="check"><input type="checkbox" bind:checked={d.first_order_only} /> First order only</label>
					<label class="check"><input type="checkbox" bind:checked={d.exclude_sale} /> Exclude sale items<Info term="exclude_sale" /></label>
				</section>

				<section class="a-card">
					<h2>Applies To</h2>
					<select class="input" bind:value={d.scope}>
						<option value="all">All Products</option>
						<option value="products">Specific Products</option>
						<option value="collections">Specific Collections</option>
					</select>
					{#if d.scope === 'products'}
						<div class="picks">
							{#each products as p (p.id)}
								<label class="check"><input type="checkbox" checked={d.product_ids.includes(p.id)} onchange={(e) => (d!.product_ids = toggle(d!.product_ids, p.id, e.currentTarget.checked))} /> {p.title}</label>
							{/each}
						</div>
					{:else if d.scope === 'collections'}
						<div class="picks">
							{#each collections as c (c.id)}
								<label class="check"><input type="checkbox" checked={d.collection_ids.includes(c.id)} onchange={(e) => (d!.collection_ids = toggle(d!.collection_ids, c.id, e.currentTarget.checked))} /> {c.title}</label>
							{/each}
						</div>
					{/if}
				</section>
				<div><button class="btn">Save Code</button></div>
			</div>
			<div class="a-stack">
				<section class="a-card">
					<h2>Rules<Info term="one_code" /></h2>
					<ul class="rules">
						<li>One code per order — this code can’t combine with any other.</li>
						<li>Commercial operator accounts can’t use codes.</li>
						<li>Affiliate links still earn commission when another code is used.</li>
					</ul>
				</section>
				{#if !isNew}<History entityType="discount" entityId={id} demo={data.demo} />{/if}
			</div>
		</form>
	{/if}
</div>

<style>
	.code {
		display: flex;
		gap: 8px;
	}
	.code input {
		font-size: 18px;
	}
	.seg {
		display: flex;
		gap: 4px;
	}
	.seg label {
		flex: 1;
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
		max-height: 260px;
		overflow-y: auto;
	}
	.rules {
		margin: 0;
		padding-left: 18px;
		font-size: 13px;
		display: grid;
		gap: 6px;
	}
</style>
