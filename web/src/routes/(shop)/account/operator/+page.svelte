<script lang="ts">
	import { onMount } from 'svelte';
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import { call, ApiFail } from '$lib/client';
	import { cart } from '$lib/cart.svelte';
	import type { Product, ProductSummary, Money } from '$lib/types';
	import SavedLists from '$lib/components/SavedLists.svelte';
	import OrgPaymentMethods from '$lib/components/OrgPaymentMethods.svelte';
	import { api, type OrderList } from '$lib/payments';

	type OrgInfo = { name: string; terms: string | null; moq: number; discount_note: string | null };
	type PastOrder = { id: string; number: string; placed_at: string; total: Money; items: { variant_id: string; qty: number }[] };

	let lists = $state<OrderList[]>([]);
	let email = $state('');
	let listName = $state('');
	let naming = $state<null | 'grid' | string>(null); // 'grid' or a past order id

	async function saveList(e: SubmitEvent) {
		e.preventDefault();
		const from = naming;
		if (!from) return;
		busy = true;
		err = null;
		try {
			const body =
				from === 'grid'
					? { name: listName, items: Object.entries(qty).filter(([, n]) => n > 0).map(([variant_id, n]) => ({ variant_id, qty: n })) }
					: { name: listName, from_order: from };
			lists = (await call<{ items: OrderList[] }>('POST', '/api/operator/lists', body)).items;
			msg = `Saved “${listName}” to your lists.`;
			naming = null;
			listName = '';
		} catch (x) {
			err = x instanceof ApiFail ? x.message : 'Couldn’t save the list.';
		} finally {
			busy = false;
		}
	}

	let org = $state<OrgInfo | null>(null);
	let products = $state<ProductSummary[]>([]);
	let past = $state<PastOrder[]>([]);
	let sel = $state<Product | null>(null);
	let qty = $state<Record<string, number>>({});
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let busy = $state(false);

	onMount(async () => {
		try {
			org = await call<OrgInfo>('GET', '/api/operator/me');
			products = (await call<{ items: ProductSummary[] }>('GET', '/api/products')).items;
			past = (await call<{ items: PastOrder[] }>('GET', '/api/operator/orders')).items;
			lists = (await api.lists()).items;
			email = (await call<{ email: string }>('GET', '/api/account/me')).email;
		} catch (e) {
			err = e instanceof ApiFail && (e.status === 401 || e.status === 403) ? 'Sign in with an approved commercial account to bulk order.' : 'Can’t load your account right now.';
		}
	});

	async function pick(slug: string) {
		sel = await call<Product>('GET', `/api/products/${slug}`);
		qty = {};
	}

	// Rows × columns: first option = columns (usually Size), second = rows (usually Colour).
	const cols = $derived(sel?.options[0]?.values ?? []);
	const rows = $derived(sel?.options[1]?.values ?? ['']);
	const cell = (r: string, c: string) =>
		sel?.variants.find((v) => v.options[sel!.options[0].name] === c && (!sel!.options[1] || v.options[sel!.options[1].name] === r));
	const units = $derived(Object.values(qty).reduce((a, b) => a + (b || 0), 0));

	async function addAll() {
		busy = true;
		err = null;
		try {
			for (const [vid, n] of Object.entries(qty)) if (n > 0) await cart.add(vid, n);
			msg = `${units} units added to cart.`;
			qty = {};
		} catch {
			err = cart.error;
		} finally {
			busy = false;
		}
	}
	async function reorder(o: PastOrder) {
		busy = true;
		try {
			for (const it of o.items) await cart.add(it.variant_id, it.qty);
		} catch {
			err = cart.error;
		} finally {
			busy = false;
		}
	}
</script>

<Seo title="Bulk Order" noindex />

<PageHead kicker="Commercial" title={org?.name ?? 'Bulk Order'} lede={org ? `Contract pricing applied${org.terms ? ` · ${org.terms} terms` : ''}${org.moq ? ` · min ${org.moq} units` : ''}` : null} />

<div class="wrap">
	{#if err}<p class="notice err">{err} <a href="/account">My Account</a></p>{/if}
	{#if msg}<p class="notice ok">{msg} <a href="/cart">View Cart</a></p>{/if}

	{#if org}
		<div class="layout">
			<nav class="list" aria-label="Products">
				<p class="label">Products</p>
				{#each products as p (p.id)}
					<button class:on={sel?.slug === p.slug} onclick={() => pick(p.slug)}>
						<span>{p.title}</span><span class="mono">{p.price.formatted}</span>
					</button>
				{/each}
			</nav>

			<section>
				{#if sel}
					<h2 class="h">{sel.title}</h2>
					<div class="scroll">
						<table class="grid">
							<thead>
								<tr><th></th>{#each cols as c (c)}<th class="label">{c}</th>{/each}</tr>
							</thead>
							<tbody>
								{#each rows as r (r)}
									<tr>
										<th class="label">{r}</th>
										{#each cols as c (c)}
											{@const v = cell(r, c)}
											<td>
												{#if v}
													<input
														type="number"
														min="0"
														inputmode="numeric"
														aria-label="{sel.title} {r} {c} quantity"
														disabled={!v.in_stock}
														value={qty[v.id] ?? ''}
														oninput={(e) => (qty[v.id] = Number(e.currentTarget.value) || 0)}
													/>
												{/if}
											</td>
										{/each}
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
					<div class="bar">
						<span class="mono">{units} units</span>
						<button class="btn" disabled={!units || busy || (!!org.moq && units < org.moq)} onclick={addAll}>Add To Cart</button>
						<button class="btn ghost" disabled={!units || busy} onclick={() => ((naming = 'grid'), (listName = sel?.title ?? ''))}>Save Grid As List</button>
					</div>
					{#if naming === 'grid'}
						<form class="name-form" onsubmit={saveList}>
							<label class="field"><span>List Name</span><input required maxlength="120" bind:value={listName} placeholder="e.g. Crew Uniform Pack" /></label>
							<button class="btn" disabled={busy}>Save List</button>
							<button type="button" class="btn ghost" onclick={() => (naming = null)}>Cancel</button>
						</form>
					{/if}
					{#if org.moq && units > 0 && units < org.moq}<p class="hint">Minimum order is {org.moq} units.</p>{/if}
				{:else}
					<p class="hint">Pick a product to open the size grid.</p>
				{/if}

				{#if past.length}
					<h2 class="h past">Reorder</h2>
					<table class="orders">
						<tbody>
							{#each past as o (o.number)}
								<tr>
									<td class="mono">#{o.number}</td>
									<td>{new Date(o.placed_at).toLocaleDateString('en-AU')}</td>
									<td class="mono">{o.total.formatted}</td>
									<td class="r acts">
										<a class="btn" href="/account/operator/reorder?order={o.id}">Reorder</a>
										<button class="btn ghost" disabled={busy} onclick={() => ((naming = o.id), (listName = `Order #${o.number}`))}>Save As List</button>
										<button class="btn ghost" disabled={busy} onclick={() => reorder(o)}>To Cart</button>
									</td>
								</tr>
								{#if naming === o.id}
									<tr>
										<td colspan="4">
											<form class="name-form" onsubmit={saveList}>
												<label class="field"><span>List Name</span><input required maxlength="120" bind:value={listName} /></label>
												<button class="btn" disabled={busy}>Save List</button>
												<button type="button" class="btn ghost" onclick={() => (naming = null)}>Cancel</button>
											</form>
										</td>
									</tr>
								{/if}
							{/each}
						</tbody>
					</table>
				{/if}

				<div class="extra">
					<SavedLists bind:lists />
					<OrgPaymentMethods {email} />
				</div>
			</section>
		</div>
	{/if}
</div>

<style>
	.layout {
		display: grid;
		grid-template-columns: 280px 1fr;
		gap: 40px;
		border-top: var(--rule-ink);
		padding-top: 24px;
	}
	.list {
		display: grid;
		align-content: start;
	}
	.list button {
		display: flex;
		justify-content: space-between;
		gap: 8px;
		padding: 12px 0;
		border: 0;
		border-bottom: var(--rule);
		background: none;
		text-align: left;
		cursor: pointer;
		font-size: 14px;
	}
	.list button.on {
		font-weight: 600;
		box-shadow: inset 2px 0 0 var(--accent);
		padding-left: 10px;
	}
	.h {
		font-size: 28px;
		margin-bottom: 20px;
	}
	.scroll {
		overflow-x: auto;
	}
	.grid {
		border-collapse: collapse;
	}
	.grid th,
	.grid td {
		padding: 4px;
		text-align: center;
	}
	.grid input {
		width: 64px;
		height: 44px;
		text-align: center;
		border: var(--rule);
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
	}
	.grid input:disabled {
		background: var(--grey-1);
	}
	.bar {
		display: flex;
		align-items: center;
		gap: 20px;
		margin-top: 20px;
	}
	.hint {
		color: var(--grey-2);
		font-size: 14px;
	}
	.past {
		margin-top: 48px;
	}
	.orders {
		width: 100%;
		border-collapse: collapse;
	}
	.orders td {
		padding: 10px 0;
		border-bottom: var(--rule);
	}
	.r {
		text-align: right;
	}
	.notice a {
		text-decoration: underline;
	}
	.acts {
		display: flex;
		gap: 8px;
		justify-content: flex-end;
		flex-wrap: wrap;
	}
	.acts .btn {
		height: 36px;
		padding: 0 14px;
	}
	.name-form {
		display: flex;
		gap: 8px;
		align-items: flex-end;
		flex-wrap: wrap;
		margin-top: 16px;
		padding: 16px;
		background: var(--grey-1);
	}
	.name-form .field {
		flex: 1 1 240px;
	}
	.extra {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 40px;
		margin-top: 56px;
		padding-top: 24px;
		border-top: var(--rule-ink);
	}
	@media (max-width: 1100px) {
		.extra {
			grid-template-columns: 1fr;
		}
	}
	.orders td {
		padding-right: 16px;
	}
	@media (max-width: 600px) {
		.orders tr {
			display: flex;
			flex-wrap: wrap;
			gap: 0 16px;
			border-bottom: var(--rule);
			padding: 10px 0;
		}
		.orders td {
			border: 0;
			padding: 0;
		}
		.orders td.acts {
			width: 100%;
			justify-content: flex-start;
			margin-top: 10px;
		}
	}
	@media (max-width: 800px) {
		.layout {
			grid-template-columns: 1fr;
		}
	}
</style>
