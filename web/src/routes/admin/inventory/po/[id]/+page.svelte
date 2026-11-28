<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { adm, qs } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { aud, date } from '$lib/admin/fmt';
	import { formatMoney } from '$lib/currency';
	import History from '$lib/admin/History.svelte';

	let { data } = $props();

	type Line = { id?: string; variant_id: string; sku: string; label: string; qty_ordered: number; qty_received: number; unit_cost: number };
	type PO = {
		id?: string;
		number?: string;
		supplier_id: string;
		supplier_name?: string;
		status: 'draft' | 'ordered' | 'partial' | 'received' | 'cancelled';
		currency: string;
		fx_to_aud: number;
		freight: number;
		duty: number;
		other_costs: number;
		ordered_at: string | null;
		expected_at: string | null;
		notes: string;
		items: Line[];
	};
	type Supplier = { id: string; name: string; currency: string; lead_days: number };

	const id = $derived(page.params.id ?? 'new');
	const isNew = $derived(id === 'new');
	let po = $state<PO | null>(null);
	let suppliers = $state<Supplier[]>([]);
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let vq = $state('');
	let found = $state<{ variant_id: string; sku: string; label: string; product_title: string }[]>([]);
	let recv = $state<Record<string, number>>({});

	const editable = $derived(po?.status === 'draft');
	const receivable = $derived(po?.status === 'ordered' || po?.status === 'partial');

	$effect(() => {
		const cur = id;
		untrack(() => {
			if (cur === 'new') po = { supplier_id: '', status: 'draft', currency: 'USD', fx_to_aud: 1.5, freight: 0, duty: 0, other_costs: 0, ordered_at: null, expected_at: null, notes: '', items: [] };
			else
				load<PO>(`/purchase-orders/${cur}`, data.demo)
					.then((r) => (po = r))
					.catch((e) => (err = e.message));
			load<{ items: Supplier[] }>('/suppliers', data.demo).then((r) => (suppliers = r.items)).catch(() => {});
		});
	});
	$effect(() => {
		const q = vq;
		if (!q || !editable) {
			found = [];
			return;
		}
		load<{ items: typeof found }>(`/variants${qs({ q })}`, data.demo).then((r) => (found = r.items)).catch(() => {});
	});

	// PO money is in the PO currency's minor units. Convert to/from major for inputs.
	const zero = (c: string) => c === 'JPY' || c === 'KRW';
	const maj = (m: number, c: string) => (zero(c) ? String(m) : (m / 100).toFixed(2));
	const min = (v: string, c: string) => Math.round(Number(v || 0) * (zero(c) ? 1 : 100));
	const fmt = (m: number) => (po ? `${formatMoney(m, po.currency)}` : '');

	/** Landed unit cost in AUD cents: (unit + extras allocated by line value / qty) × fx. Mirrors the api. */
	const landed = $derived.by(() => {
		if (!po) return {} as Record<string, number>;
		const total = po.items.reduce((s, l) => s + l.unit_cost * l.qty_ordered, 0);
		const extras = po.freight + po.duty + po.other_costs;
		const out: Record<string, number> = {};
		for (const l of po.items) {
			const share = total ? (l.unit_cost * l.qty_ordered) / total : 0;
			const perUnit = l.qty_ordered ? (extras * share) / l.qty_ordered : 0;
			const aud100 = (l.unit_cost + perUnit) * po.fx_to_aud;
			out[l.variant_id] = Math.round(zero(po.currency) ? aud100 * 100 : aud100);
		}
		return out;
	});
	const goods = $derived(po ? po.items.reduce((s, l) => s + l.unit_cost * l.qty_ordered, 0) : 0);

	function addLine(v: { variant_id: string; sku: string; label: string; product_title: string }) {
		if (!po || po.items.some((l) => l.variant_id === v.variant_id)) return;
		po.items.push({ variant_id: v.variant_id, sku: v.sku, label: `${v.product_title} — ${v.label}`, qty_ordered: 1, qty_received: 0, unit_cost: 0 });
		vq = '';
	}
	function pickSupplier(sid: string) {
		const s = suppliers.find((x) => x.id === sid);
		if (!po || !s) return;
		po.supplier_id = sid;
		po.currency = s.currency;
		if (s.currency === 'AUD') po.fx_to_aud = 1;
		if (!po.expected_at) po.expected_at = new Date(Date.now() + s.lead_days * 864e5).toISOString();
	}

	async function act(fn: () => Promise<unknown>, ok: string) {
		err = null;
		try {
			await fn();
			msg = ok;
		} catch (x) {
			err = (x as Error).message;
		}
	}
	async function save() {
		if (!po) return;
		if (!po.supplier_id) return (err = 'Choose a supplier.');
		if (!po.items.length) return (err = 'Add at least one line.');
		await act(async () => {
			if (isNew) {
				const r = await adm.post<{ id: string }>('/purchase-orders', po);
				goto(`/admin/inventory/po/${r.id}`, { replaceState: true });
			} else await adm.put(`/purchase-orders/${id}`, po);
		}, 'Saved');
	}
	const markOrdered = () =>
		act(async () => {
			const r = await adm.post<PO>(`/purchase-orders/${id}/order`, {});
			po = r;
		}, 'Marked as ordered');
	const cancel = () => confirm('Cancel this PO?') && act(async () => (po = await adm.post<PO>(`/purchase-orders/${id}/cancel`, {})), 'Cancelled');
	function fillRemaining() {
		for (const l of po?.items ?? []) if (l.id) recv[l.id] = l.qty_ordered - l.qty_received;
	}
	async function receive() {
		const lines = Object.entries(recv)
			.filter(([, q]) => q > 0)
			.map(([item_id, qty]) => ({ item_id, qty }));
		if (!lines.length) return (err = 'Enter quantities received.');
		for (const l of po!.items) if (l.id && (recv[l.id] ?? 0) > l.qty_ordered - l.qty_received) return (err = `${l.sku}: receiving more than outstanding.`);
		await act(async () => {
			po = await adm.post<PO>(`/purchase-orders/${id}/receive`, { lines });
			recv = {};
		}, 'Stock received — average landed cost updated.');
	}
</script>

<div class="a-page wide">
	<header class="a-head">
		<div><p class="label"><a href="/admin/inventory?tab=po">Purchase Orders</a> / {isNew ? 'New' : (po?.number ?? id)}</p><h1>{po?.number ?? 'New Purchase Order'}</h1></div>
		{#if po}
			<div class="actions">
				<span class="pill">{po.status}</span>
				{#if editable}<button class="btn ghost a-btn" onclick={save}>Save Draft</button>{/if}
				{#if editable && !isNew}<button class="btn a-btn" onclick={markOrdered}>Mark Ordered</button>{/if}
				{#if !isNew && (po.status === 'draft' || po.status === 'ordered')}<button class="btn ghost a-btn" onclick={cancel}>Cancel PO</button>{/if}
			</div>
		{/if}
	</header>
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if msg}<p class="notice ok" role="status">{msg}</p>{/if}

	{#if po}
		<div class="a-grid">
			<div class="a-stack">
				<section class="a-card">
					<h2>Lines</h2>
					{#if editable}
						<div class="add">
							<input class="input" placeholder="Add variant — search SKU or product" bind:value={vq} />
							{#if found.length}
								<ul class="found">{#each found as v (v.variant_id)}<li><button type="button" onclick={() => addLine(v)}>{v.product_title} — {v.label} <span class="mono label">{v.sku}</span></button></li>{/each}</ul>
							{/if}
						</div>
					{/if}
					<div class="scroll">
						<table class="a-table">
							<thead>
								<tr>
									<th>Variant</th><th class="r">Ordered</th><th class="r">Received</th><th class="r">Unit ({po.currency})</th><th class="r">Line</th><th class="r">Landed / Unit (AUD)<Info term="landed_cost" /></th>
									{#if receivable}<th class="r">Receive Now</th>{/if}
									{#if editable}<th></th>{/if}
								</tr>
							</thead>
							<tbody>
								{#each po.items as l, i (l.variant_id)}
									<tr>
										<td>{l.label}<br /><span class="mono label">{l.sku}</span></td>
										<td class="r">{#if editable}<input class="cell n" type="number" min="1" bind:value={l.qty_ordered} />{:else}<span class="mono">{l.qty_ordered}</span>{/if}</td>
										<td class="r mono">{l.qty_received}</td>
										<td class="r">{#if editable}<input class="cell n" inputmode="decimal" value={maj(l.unit_cost, po.currency)} onchange={(e) => (l.unit_cost = min(e.currentTarget.value, po!.currency))} />{:else}<span class="mono">{fmt(l.unit_cost)}</span>{/if}</td>
										<td class="r mono">{fmt(l.unit_cost * l.qty_ordered)}</td>
										<td class="r mono"><strong>{aud(landed[l.variant_id])}</strong></td>
										{#if receivable}
											<td class="r">{#if l.id && l.qty_received < l.qty_ordered}<input class="cell n" type="number" min="0" max={l.qty_ordered - l.qty_received} value={recv[l.id] ?? ''} oninput={(e) => (recv[l.id!] = Number(e.currentTarget.value) || 0)} aria-label="Receive {l.sku}" />{:else}<span class="label">Done</span>{/if}</td>
										{/if}
										{#if editable}<td><button class="btn ghost a-btn" onclick={() => po!.items.splice(i, 1)} aria-label="Remove line">✕</button></td>{/if}
									</tr>
								{:else}
									<tr><td colspan="8" class="a-empty">No lines yet.</td></tr>
								{/each}
							</tbody>
							<tfoot><tr><td colspan="4" class="r">Goods</td><td class="r mono">{fmt(goods)}</td><td colspan="3"></td></tr></tfoot>
						</table>
					</div>
					{#if receivable}
						<div class="row"><button class="btn ghost a-btn" onclick={fillRemaining}>Fill All Outstanding</button><button class="btn a-btn" onclick={receive}>Receive Stock</button></div>
						<p class="hint">Partial receipts are fine. Each receipt adds stock movements and recomputes weighted-average landed cost.<Info term="weighted_avg_cost" /></p>
					{/if}
				</section>
			</div>
			<div class="a-stack">
				<section class="a-card">
					<h2>Supplier</h2>
					<select class="input" value={po.supplier_id} disabled={!editable} onchange={(e) => pickSupplier(e.currentTarget.value)}>
						<option value="" disabled>Choose…</option>
						{#each suppliers as s (s.id)}<option value={s.id}>{s.name}</option>{/each}
					</select>
					<div class="a-row">
						<label class="field"><span>Ordered</span><input value={date(po.ordered_at)} disabled /></label>
						<label class="field"><span>Expected</span><input type="date" disabled={!editable} value={po.expected_at?.slice(0, 10) ?? ''} onchange={(e) => (po!.expected_at = e.currentTarget.value ? new Date(e.currentTarget.value).toISOString() : null)} /></label>
					</div>
				</section>
				<section class="a-card">
					<h2>Costs & FX</h2>
					<div class="a-row">
						<label class="field"><span>Currency</span><input value={po.currency} disabled /></label>
						<label class="field"><span>FX → AUD<Info term="fx_rate" /></span><input type="number" step="0.0001" min="0" bind:value={po.fx_to_aud} disabled={!editable && po.status !== 'ordered'} /></label>
					</div>
					<div class="a-row">
						<label class="field"><span>Freight<Info term="freight_allocation" /></span><input inputmode="decimal" value={maj(po.freight, po.currency)} disabled={!editable} onchange={(e) => (po!.freight = min(e.currentTarget.value, po!.currency))} /></label>
						<label class="field"><span>Duty</span><input inputmode="decimal" value={maj(po.duty, po.currency)} disabled={!editable} onchange={(e) => (po!.duty = min(e.currentTarget.value, po!.currency))} /></label>
						<label class="field"><span>Other</span><input inputmode="decimal" value={maj(po.other_costs, po.currency)} disabled={!editable} onchange={(e) => (po!.other_costs = min(e.currentTarget.value, po!.currency))} /></label>
					</div>
					<p class="hint">Freight, duty and other costs are allocated across lines by value. Landed = (unit + allocated extras) × FX.</p>
					<dl>
						<dt>Goods</dt><dd class="mono">{fmt(goods)}</dd>
						<dt>Extras</dt><dd class="mono">{fmt(po.freight + po.duty + po.other_costs)}</dd>
						<dt>Total AUD</dt><dd class="mono"><strong>{aud(Math.round((goods + po.freight + po.duty + po.other_costs) * po.fx_to_aud * (zero(po.currency) ? 100 : 1)))}</strong></dd>
					</dl>
				</section>
				<section class="a-card">
					<h2>Notes</h2>
					<textarea class="input" style="height:80px;padding:10px" bind:value={po.notes} disabled={!editable}></textarea>
				</section>
				{#if !isNew}<History entityType="purchase_order" entityId={id} demo={data.demo} />{/if}
			</div>
		</div>
	{/if}
</div>

<style>
	.wide {
		max-width: 1440px;
	}
	.scroll {
		overflow-x: auto;
	}
	.n {
		max-width: 90px;
		text-align: right;
	}
	.add {
		position: relative;
	}
	.found {
		list-style: none;
		margin: 4px 0 0;
		padding: 0;
		border: 1px solid var(--grey-3);
		max-height: 220px;
		overflow: auto;
	}
	.found button {
		width: 100%;
		text-align: left;
		border: 0;
		background: var(--white);
		padding: 8px 10px;
		cursor: pointer;
	}
	.found button:hover {
		background: var(--grey-1);
	}
	.row {
		display: flex;
		gap: 8px;
	}
	.hint {
		font-size: 12px;
		color: var(--grey-2);
		margin: 0;
	}
	dl {
		display: grid;
		grid-template-columns: 1fr auto;
		gap: 6px;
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
		text-align: right;
	}
</style>
