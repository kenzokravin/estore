<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { adm } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import History from '$lib/admin/History.svelte';
	import type { Money } from '$lib/types';

	let { data } = $props();

	type Order = {
		id: string;
		number: string;
		placed_at: string;
		status: string;
		email: string;
		channel: string;
		total: Money;
		code: string | null;
		items: { title: string; options: Record<string, string>; qty: number; line: Money; sku: string }[];
		shipping_address: { name: string; line1: string; line2?: string; city: string; state: string; postcode: string; country: string } | null;
		carrier: string | null;
		tracking: string | null;
		radar_risk_level: 'normal' | 'elevated' | 'highest' | null;
		radar_risk_score: number | null;
		events: { at: string; type: string; data: Record<string, unknown>; actor: string }[];
	};

	const id = $derived(page.params.id ?? '');
	let o = $state<Order | null>(null);
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let carrier = $state('Australia Post');
	let tracking = $state('');
	let shipCost = $state('');
	let histKey = $state(0);

	const refresh = (cur: string) =>
		load<Order>(`/orders/${cur}`, data.demo)
			.then((r) => (o = r))
			.catch((e) => (err = e.message));
	$effect(() => {
		const cur = id;
		untrack(() => refresh(cur));
	});

	async function ship(e: SubmitEvent) {
		e.preventDefault();
		err = null;
		try {
			await adm.post(`/orders/${id}/ship`, { carrier, tracking, shipping_cost_aud: shipCost.trim() ? Math.round(Number(shipCost) * 100) : undefined });
			msg = 'Marked shipped — customer emailed with tracking.';
			await refresh(id);
			histKey++;
		} catch (x) {
			err = (x as Error).message;
		}
	}
	async function refund() {
		if (!confirm(`Refund order #${o?.number} in full via Stripe? Affiliate commission will be reversed.`)) return;
		try {
			const r = await adm.post<{ status: 'processed' | 'pending'; needs_approval?: boolean }>(`/orders/${id}/refund`, { restock: true });
			msg = r.status === 'pending' ? 'Refund requested — pending owner approval (see Returns).' : 'Refund issued.';
			await refresh(id);
			histKey++;
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label"><a href="/admin/orders">Orders</a> / #{o?.number ?? id}</p><h1>Order #{o?.number ?? id}</h1></div>
		{#if o}
			<div class="actions">
				{#if o.radar_risk_level}<span class="risk {o.radar_risk_level}" title="Stripe Radar score {o.radar_risk_score ?? '—'}">Radar: {o.radar_risk_level}{o.radar_risk_score != null ? ` · ${o.radar_risk_score}` : ''}</span>{/if}
				<span class="pill {o.status}">{o.status}</span>
				{#if (data.me?.role === 'owner' || data.me?.role === 'fulfilment') && o.status !== 'refunded'}<button class="btn ghost a-btn" onclick={refund}>Refund</button>{/if}
			</div>
		{/if}
	</header>
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if msg}<p class="notice ok" role="status">{msg}</p>{/if}

	{#if o}
		<div class="a-grid">
			<div class="a-stack">
				<section class="a-card">
					<h2>Items</h2>
					<table class="a-table">
						<thead><tr><th>Item</th><th>SKU</th><th class="r">Qty</th><th class="r">Total</th></tr></thead>
						<tbody>
							{#each o.items as it, i (i)}
								<tr><td>{it.title}<br /><span class="label">{Object.values(it.options).join(' / ')}</span></td><td class="mono">{it.sku}</td><td class="r mono">{it.qty}</td><td class="r mono">{it.line.formatted}</td></tr>
							{/each}
						</tbody>
						<tfoot><tr><td colspan="3" class="r label">Total{o.code ? ` (code ${o.code})` : ''}</td><td class="r mono"><strong>{o.total.formatted}</strong></td></tr></tfoot>
					</table>
				</section>

				{#if o.status === 'paid'}
					<form class="a-card" onsubmit={ship}>
						<h2>Fulfil</h2>
						<div class="a-row">
							<label class="field"><span>Carrier</span><select bind:value={carrier}><option>Australia Post</option><option>StarTrack</option><option>Other</option></select></label>
							<label class="field"><span>Tracking Number</span><input required bind:value={tracking} class="mono" /></label>
							<label class="field"><span>Actual Postage (AUD, optional)</span><input inputmode="decimal" bind:value={shipCost} class="mono" placeholder="e.g. 11.40" /></label>
						</div>
						<div><button class="btn">Mark Shipped & Email Customer</button></div>
					</form>
				{:else if o.tracking}
					<section class="a-card"><h2>Shipment</h2><p>{o.carrier} · <span class="mono">{o.tracking}</span></p></section>
				{/if}
			</div>
			<div class="a-stack">
				<section class="a-card">
					<h2>Customer</h2>
					<p>{o.email}</p>
					<p class="label">Placed {new Date(o.placed_at).toLocaleString('en-AU')}</p>
					<p class="label">Channel: {o.channel}</p>
				</section>
				{#if o.shipping_address}
					<section class="a-card">
						<h2>Ship To</h2>
						<address>
							{o.shipping_address.name}<br />{o.shipping_address.line1}<br />
							{#if o.shipping_address.line2}{o.shipping_address.line2}<br />{/if}
							{o.shipping_address.city} {o.shipping_address.state} {o.shipping_address.postcode}<br />{o.shipping_address.country}
						</address>
					</section>
				{/if}
				<section class="a-card">
					<h2>Timeline</h2>
					<ol class="tl">
						{#each [...(o.events ?? [])].reverse() as ev, i (i)}
							<li>
								<span class="mono t">{ev.type}</span>
								<span class="label">{new Date(ev.at).toLocaleString('en-AU', { dateStyle: 'short', timeStyle: 'short' })} · {ev.actor}</span>
								{#if ev.data && Object.keys(ev.data).length}<span class="dd mono">{Object.entries(ev.data).map(([k, v]) => `${k}: ${typeof v === 'object' ? JSON.stringify(v) : v}`).join(' · ')}</span>{/if}
							</li>
						{:else}
							<li class="label">No events yet.</li>
						{/each}
					</ol>
				</section>
				{#key histKey}<History entityType="order" entityId={id} demo={data.demo} />{/key}
			</div>
		</div>
	{/if}
</div>

<style>
	p {
		margin: 0;
	}
	.tl {
		list-style: none;
		margin: 0;
		padding: 0 0 0 14px;
		border-left: 1px solid var(--ink);
		display: grid;
		gap: 12px;
	}
	.tl li {
		position: relative;
		display: grid;
		gap: 2px;
	}
	.tl li::before {
		content: '';
		position: absolute;
		left: -18px;
		top: 5px;
		width: 7px;
		height: 7px;
		background: var(--ink);
	}
	.tl .t {
		font-size: 12px;
	}
	.tl .dd {
		font-size: 11px;
		color: #3a3a38;
		word-break: break-word;
	}
	address {
		font-style: normal;
		font-size: 14px;
		line-height: 1.6;
	}
</style>
