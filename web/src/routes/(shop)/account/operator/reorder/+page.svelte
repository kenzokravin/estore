<script lang="ts">
	// PLAN 53: one-click reorder review. Lines are re-priced on the server at today's effective price
	// (contract / % / sale), stock + MOQ checked; flagged lines offer same-product alternatives.
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { env } from '$env/dynamic/public';
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import MethodTile from '$lib/components/MethodTile.svelte';
	import { call, ApiFail } from '$lib/client';
	import { newKey, optionsLabel, payErr, type ConfirmResult, type Review, type ReviewLine } from '$lib/payments';

	let data = $state<Review | null>(null);
	let lines = $state<{ variant_id: string; qty: number }[]>([]);
	let pay = $state<string | 'invoice' | null>(null);
	let po = $state('');
	let err = $state<string | null>(null);
	let loading = $state(true);
	let checking = $state(false);
	let placing = $state(false);
	let result = $state<ConfirmResult | null>(null);
	// One idempotency key per Confirm intent: a retried click (timeout, double tap) reuses it; any edit or
	// a definite failure starts a new one.
	let key = $state(newKey());
	let timer: ReturnType<typeof setTimeout> | undefined;

	const params = $derived(page.url.searchParams);
	const sourceBody = () => ({ order_id: params.get('order') ?? undefined, list_id: params.get('list') ?? undefined });

	async function load(withLines = false) {
		checking = true;
		err = null;
		try {
			const r = await call<Review>('POST', '/api/operator/reorder/review', withLines ? { ...sourceBody(), lines } : sourceBody());
			data = r;
			if (!withLines) lines = r.review.lines.map((l) => ({ variant_id: l.variant_id, qty: l.qty }));
			if (pay === null) {
				const def = r.payment.methods.find((m) => m.is_default) ?? r.payment.methods[0];
				pay = def ? def.id : r.payment.invoice_terms ? 'invoice' : null;
			}
		} catch (e) {
			err = e instanceof ApiFail && e.status === 404 ? 'That order or list isn’t available to your organisation.' : payErr(e, 'Can’t load this reorder.');
		} finally {
			checking = false;
			loading = false;
		}
	}

	function changed() {
		key = newKey();
		clearTimeout(timer);
		timer = setTimeout(() => load(true), 250);
	}
	const setQty = (vid: string, q: number) => ((lines = lines.map((l) => (l.variant_id === vid ? { ...l, qty: Math.max(0, Math.min(10000, q || 0)) } : l))), changed());
	const swap = (from: ReviewLine, to: string) => ((lines = lines.map((l) => (l.variant_id === from.variant_id ? { variant_id: to, qty: Math.max(l.qty, 1) } : l))), changed());
	const drop = (vid: string) => ((lines = lines.filter((l) => l.variant_id !== vid)), changed());

	async function complete(orderId: string) {
		result = await call<ConfirmResult>('POST', `/api/operator/reorder/${orderId}/complete`);
	}

	async function confirm() {
		if (!data || !pay) return;
		placing = true;
		err = null;
		try {
			const r = await call<ConfirmResult>('POST', '/api/operator/reorder/confirm', {
				lines: lines.filter((l) => l.qty > 0),
				payment_method_id: pay === 'invoice' ? undefined : pay,
				pay_by_invoice: pay === 'invoice',
				po_number: po || undefined,
				idempotency_key: key,
				source: data.source
			});
			if (r.status === 'requires_action' && r.client_secret && r.order_id) {
				// 3DS: Stripe.js runs the challenge in this browser, then we re-check on the server.
				const pk = env.PUBLIC_STRIPE_PUBLISHABLE_KEY;
				if (!pk) throw new ApiFail(422, 'payments_unavailable', 'Payments aren’t configured yet');
				const { loadStripe } = await import('@stripe/stripe-js');
				const stripe = await loadStripe(pk);
				if (!stripe) throw new Error('Stripe failed to load');
				const na = await stripe.handleNextAction({ clientSecret: r.client_secret });
				await complete(r.order_id);
				if (na.error && result?.status !== 'succeeded') err = na.error.message ?? 'Authentication failed.';
			} else result = r;
			if (result?.status === 'failed') {
				err = result.message ?? 'Payment was declined.';
				result = null;
				key = newKey();
			}
		} catch (e) {
			// Network failure: keep the key so a retry can't double-charge. A definite refusal: new key.
			if (!(e instanceof ApiFail && e.status === 0)) key = newKey();
			err = payErr(e);
			if (e instanceof ApiFail && e.code === 'reorder_invalid') load(true);
		} finally {
			placing = false;
		}
	}

	onMount(async () => {
		const placed = params.get('placed');
		if (placed) {
			try {
				await complete(placed);
			} catch (e) {
				err = payErr(e);
			}
			loading = false;
			return;
		}
		await load();
	});

	const STATUS: Record<string, string> = {
		ok: 'Ready',
		below_moq: 'Below Minimum',
		insufficient_stock: 'Low Stock',
		out_of_stock: 'Out Of Stock',
		unavailable: 'Unavailable'
	};
	const title = $derived(
		data?.source.list_name ? `Reorder: ${data.source.list_name}` : data?.source.order_number ? `Reorder #${data.source.order_number}` : 'Reorder'
	);
	const flagged = $derived(data?.review.lines.filter((l) => l.status !== 'ok').length ?? 0);
</script>

<Seo title="Reorder" noindex />

<PageHead kicker="Commercial · Review" title={result ? 'Order Placed' : title} lede={result ? null : 'Prices, stock and minimums are checked again now — nothing is charged until you confirm.'} />

<div class="wrap">
	<p class="crumbs label"><a href="/account/operator">Bulk Order</a> / Reorder</p>
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}

	{#if result}
		<div class="done" role="status">
			{#if result.status === 'succeeded'}
				<p class="label">Paid</p>
				<h2 class="h">Order #{result.order_number} Confirmed</h2>
				<p>We’ve emailed your confirmation. Tracking follows as soon as it ships.</p>
			{:else if result.status === 'processing'}
				<p class="label">Direct Debit Submitted</p>
				<h2 class="h">Order #{result.order_number} Placed</h2>
				<p>Bank debits take 2–3 business days to clear. Your stock is reserved and we’ll confirm once it lands.</p>
			{:else if result.status === 'invoiced'}
				<p class="label">Invoiced</p>
				<h2 class="h">Order #{result.order_number} Invoiced</h2>
				<p>Your invoice is on its way to your inbox.{#if result.invoice_url} <a href={result.invoice_url} target="_blank" rel="noopener noreferrer">View Invoice</a>{/if}</p>
			{:else}
				<p class="label">Awaiting Payment</p>
				<h2 class="h">Order #{result.order_number}</h2>
				<p>We’re still waiting on your bank. Check back in a moment.</p>
			{/if}
			<div class="row"><a class="btn" href="/account/operator">Back To Bulk Order</a><a class="btn ghost" href="/account">Order History</a></div>
		</div>
	{:else if loading}
		<p class="label">Checking prices and stock…</p>
	{:else if data}
		<div class="layout">
			<section aria-labelledby="lines-h">
				<div class="head">
					<h2 id="lines-h" class="h">Items</h2>
					<span class="label" aria-live="polite">{checking ? 'Rechecking…' : flagged ? `${flagged} line${flagged === 1 ? '' : 's'} need attention` : 'All lines ready'}</span>
				</div>
				<div class="scroll">
					<table>
						<thead class="label"><tr><th>Item</th><th class="r">Unit</th><th class="r">Qty</th><th class="r">Line</th><th></th></tr></thead>
						<tbody>
							{#each data.review.lines as l (l.variant_id)}
								<tr class:flag={l.status !== 'ok'}>
									<td>
										<strong>{l.title}</strong><br />
										<span class="label">{optionsLabel(l.options)}{#if l.sku}{' · '}{l.sku}{/if}</span>
										<span class="status label" class:bad={l.status !== 'ok'}>{STATUS[l.status]}{#if l.message && ['insufficient_stock', 'below_moq'].includes(l.status)}{' — '}{l.message}{/if}</span>
										{#if l.alternatives.length}
											<span class="alts">
												<span class="label">Swap To</span>
												{#each l.alternatives as a (a.variant_id)}
													<button class="chip" disabled={checking} onclick={() => swap(l, a.variant_id)} title="{a.stock} in stock · {a.unit.formatted}">{optionsLabel(a.options) || a.sku}</button>
												{/each}
											</span>
										{/if}
									</td>
									<td class="r num">
										{#if l.unit}{l.unit.formatted}{:else}—{/if}
										{#if l.was && l.unit && l.was.amount !== l.unit.amount}<br /><span class="was" title="Price on the original order">was {l.was.formatted}</span>{/if}
										{#if l.on_sale}<br /><span class="sale label">Sale</span>{/if}
									</td>
									<td class="r">
										<input
											type="number"
											min="0"
											max="10000"
											inputmode="numeric"
											aria-label="{l.title} {optionsLabel(l.options)} quantity"
											value={lines.find((x) => x.variant_id === l.variant_id)?.qty ?? l.qty}
											onchange={(e) => setQty(l.variant_id, Number(e.currentTarget.value))}
											disabled={l.status === 'unavailable'}
										/>
										{#if l.moq > 1}<br /><span class="label">Min {l.moq}</span>{/if}
									</td>
									<td class="r num">{l.status === 'ok' && l.line ? l.line.formatted : '—'}</td>
									<td class="r"><button class="x" aria-label="Remove {l.title}" onclick={() => drop(l.variant_id)}>Remove</button></td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</section>

			<aside class="side" aria-labelledby="pay-h">
				<div class="sum">
					<p class="label">Summary · {data.review.currency}</p>
					<dl>
						<dt>Items ({data.review.units} units)</dt><dd class="num">{data.review.subtotal.formatted}</dd>
						<dt>Operator Freight</dt><dd class="num">{data.review.shipping.formatted}</dd>
						<dt class="tot">Total inc GST</dt><dd class="num tot">{data.review.total.formatted}</dd>
					</dl>
				</div>

				<h2 id="pay-h" class="h sm">Pay With</h2>
				<div class="pay" role="radiogroup" aria-label="Payment">
					{#each data.payment.methods as m (m.id)}
						<MethodTile {m} selectable selected={pay === m.id} onselect={() => ((pay = m.id), (key = newKey()))} />
					{/each}
					{#if data.payment.invoice_terms}
						<button type="button" class="inv" class:on={pay === 'invoice'} aria-pressed={pay === 'invoice'} onclick={() => ((pay = 'invoice'), (key = newKey()))}>
							<span class="radio" aria-hidden="true"></span>
							<span><strong>Invoice · Net {data.payment.invoice_terms}</strong><br /><span class="label">Emailed by Stripe, pay by bank transfer or card</span></span>
						</button>
					{/if}
					{#if !data.payment.methods.length && !data.payment.invoice_terms}
						<p class="empty">No saved payment method yet. {data.role === 'org_admin' ? 'Add one on the Bulk Order page.' : 'Ask your org admin to add one.'} <a href="/account/operator">Bulk Order</a></p>
					{/if}
				</div>
				{#if pay === 'invoice'}
					<label class="field"><span>PO Number (Optional)</span><input bind:value={po} maxlength="60" /></label>
				{/if}
				{#if !data.payment.configured}<p class="hint">Payments are offline right now — you can review, but confirming will fail until they’re back.</p>{/if}
				<button class="btn block" disabled={!data.review.ok || !pay || placing || checking} onclick={confirm}>
					{placing ? 'Placing Order…' : pay === 'invoice' ? 'Confirm & Invoice' : `Confirm & Pay ${data.review.total.formatted}`}
				</button>
				{#if !data.review.ok}<p class="hint">Fix or remove the flagged lines to continue.</p>{/if}
				<p class="fine">Card payments may ask your bank to verify (3D Secure). Bank debits run under your organisation’s Direct Debit Request.</p>
			</aside>
		</div>
	{/if}
</div>

<style>
	.crumbs {
		margin: 0 0 24px;
		color: var(--grey-2);
	}
	.crumbs a {
		color: var(--ink);
		text-decoration: underline;
	}
	.layout {
		display: grid;
		grid-template-columns: 1fr 380px;
		gap: 48px;
		border-top: var(--rule-ink);
		padding-top: 24px;
		align-items: start;
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 12px;
		margin-bottom: 12px;
	}
	.h {
		font-size: 28px;
		margin: 0;
	}
	.h.sm {
		font-size: 20px;
		margin: 24px 0 12px;
	}
	.scroll {
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		min-width: 560px;
	}
	th,
	td {
		text-align: left;
		padding: 14px 10px 14px 0;
		border-bottom: var(--rule);
		font-weight: 400;
		vertical-align: top;
	}
	.r {
		text-align: right;
	}
	.num {
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	tr.flag td:first-child {
		box-shadow: inset 2px 0 0 var(--danger);
		padding-left: 10px;
	}
	.status {
		display: block;
		margin-top: 6px;
		color: var(--ok);
	}
	.status.bad {
		color: var(--danger);
	}
	.alts {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		align-items: center;
		margin-top: 8px;
	}
	.chip {
		height: 30px;
		padding: 0 10px;
		border: 1px solid var(--ink);
		background: var(--white);
		font: inherit;
		font-size: 12px;
		cursor: pointer;
		transition:
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	.chip:hover:not(:disabled) {
		background: var(--ink);
		color: var(--white);
	}
	.was {
		font-size: 12px;
		color: var(--grey-2);
		text-decoration: line-through;
	}
	.sale {
		color: var(--accent);
	}
	td input {
		width: 76px;
		height: 40px;
		text-align: center;
		border: var(--rule);
		font: inherit;
		font-variant-numeric: tabular-nums;
	}
	.x {
		border: 0;
		background: none;
		padding: 0;
		font: inherit;
		font-size: 12px;
		text-decoration: underline;
		cursor: pointer;
		color: var(--grey-2);
	}
	.side {
		position: sticky;
		top: calc(var(--header-h) + 24px);
		display: grid;
		gap: 0;
	}
	.sum {
		background: var(--grey-1);
		padding: 20px;
	}
	dl {
		display: grid;
		grid-template-columns: 1fr auto;
		gap: 8px 16px;
		margin: 12px 0 0;
	}
	dt,
	dd {
		margin: 0;
		font-size: 14px;
	}
	.tot {
		font-weight: 700;
		font-size: 16px;
		padding-top: 8px;
		border-top: var(--rule-ink);
	}
	.pay {
		display: grid;
		gap: 8px;
		margin-bottom: 16px;
	}
	.inv {
		display: flex;
		gap: 16px;
		align-items: center;
		padding: 16px;
		border: var(--rule);
		background: var(--white);
		text-align: left;
		font: inherit;
		cursor: pointer;
		transition: border-color var(--dur-fast) var(--ease);
	}
	.inv:hover,
	.inv.on {
		border-color: var(--ink);
	}
	.inv.on {
		box-shadow: inset 0 0 0 1px var(--ink);
	}
	.radio {
		flex: none;
		width: 16px;
		height: 16px;
		border: 1px solid var(--ink);
		border-radius: 50%;
	}
	.inv.on .radio {
		background: radial-gradient(circle, var(--ink) 0 4px, transparent 5px);
	}
	.side .field {
		margin-bottom: 16px;
	}
	.hint {
		color: var(--grey-2);
		font-size: 13px;
		margin: 12px 0 0;
	}
	.fine {
		color: var(--grey-2);
		font-size: 12px;
		margin: 16px 0 0;
	}
	.empty {
		background: var(--grey-1);
		padding: 16px;
		margin: 0;
		font-size: 14px;
	}
	.empty a,
	.done a:not(.btn) {
		text-decoration: underline;
	}
	.done {
		border-top: var(--rule-ink);
		padding-top: 24px;
		display: grid;
		gap: 12px;
		max-width: 640px;
	}
	.done p {
		margin: 0;
	}
	.row {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
		margin-top: 12px;
	}
	@media (max-width: 960px) {
		.layout {
			grid-template-columns: 1fr;
			gap: 32px;
		}
		.side {
			position: static;
		}
	}
	@media (max-width: 600px) {
		table {
			min-width: 0;
		}
		thead {
			display: none;
		}
		tr {
			display: grid;
			grid-template-columns: 1fr auto;
			border-bottom: var(--rule);
			padding: 12px 0;
		}
		td {
			border: 0;
			padding: 4px 0;
		}
		td:first-child {
			grid-column: 1 / -1;
		}
		tr.flag td:first-child {
			padding-left: 10px;
		}
	}
</style>
