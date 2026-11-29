<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { load } from '../mock';
	import { qs } from '../api';
	import { aud, date, dt, num } from '../fmt';

	let { demo, from, to }: { demo: boolean; from: string; to: string } = $props();

	type Issue = { kind: 'missing_charge' | 'missing_order' | 'amount_mismatch' | 'refund_unlinked'; order_number: string | null; charge_id: string | null; order_aud: number | null; charge_aud: number | null; at: string };
	type R = {
		summary: { orders: number; charges: number; matched: number; missing_charge: number; missing_order: number; amount_mismatch: number; refunds_unlinked: number };
		issues: Issue[];
		payouts: { id: string; amount_aud: number; arrival_date: string; status: string; txn_count: number }[];
	};
	type Payout = { id: string; amount_aud: number; arrival_date: string; status: string; txns: { id: string; type: string; amount_aud: number; fee_aud: number; net_aud: number; order_number: string | null; created: string }[] };

	let r = $state<R | null>(null);
	let err = $state<string | null>(null);
	let open = $state<string | null>(null);
	let payout = $state<Payout | null>(null);

	$effect(() => {
		load<R>(`/finance/reconciliation${qs({ from, to })}`, demo)
			.then((x) => (r = x))
			.catch((e) => (err = e.message));
	});
	async function drill(id: string) {
		if (open === id) {
			open = null;
			return;
		}
		open = id;
		payout = null;
		payout = await load<Payout>(`/finance/payouts/${id}`, demo).catch(() => null);
	}
	const LABEL: Record<Issue['kind'], string> = {
		missing_charge: 'Order without charge',
		missing_order: 'Charge without order',
		amount_mismatch: 'Amount mismatch',
		refund_unlinked: 'Refund not linked'
	};
</script>

{#if err}<p class="notice err">{err}</p>{/if}
{#if r}
	<div class="kpis">
		<div><p class="label">Orders</p><p class="k">{num(r.summary.orders)}</p></div>
		<div><p class="label">Stripe Charges</p><p class="k">{num(r.summary.charges)}</p></div>
		<div><p class="label">Matched<Info term="reconciliation" /></p><p class="k">{num(r.summary.matched)}</p></div>
		<div><p class="label">Issues</p><p class="k" class:down={r.issues.length > 0}>{r.issues.length}</p><p class="d">{r.summary.missing_order} no order · {r.summary.missing_charge} no charge · {r.summary.amount_mismatch} mismatch · {r.summary.refunds_unlinked} refund</p></div>
	</div>
	<section class="a-card">
		<h2>Orders ⇄ Charges<Info term="reconciliation" /></h2>
		<div class="a-scroll">
			<table class="a-table">
				<thead><tr><th>Issue</th><th>Order</th><th>Charge</th><th class="r">Order Amt</th><th class="r">Charge Amt</th><th>When</th></tr></thead>
				<tbody>
					{#each r.issues as i, k (k)}
						<tr class="thin">
							<td>{LABEL[i.kind]}</td>
							<td class="mono">{#if i.order_number}<a href="/admin/orders/{i.order_number}">#{i.order_number}</a>{:else}—{/if}</td>
							<td class="mono">{i.charge_id ?? '—'}</td>
							<td class="r mono">{aud(i.order_aud)}</td>
							<td class="r mono">{aud(i.charge_aud)}</td>
							<td class="mono">{dt(i.at)}</td>
						</tr>
					{:else}
						<tr><td colspan="6" class="a-empty">Everything reconciles.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</section>
	<section class="a-card" style="margin-top:20px">
		<h2>Payouts<Info term="payout" /></h2>
		<div class="a-scroll">
			<table class="a-table">
				<thead><tr><th>Payout</th><th>Arrival</th><th>Status</th><th class="r">Txns</th><th class="r">Amount</th><th></th></tr></thead>
				<tbody>
					{#each r.payouts as p (p.id)}
						<tr class="click" onclick={() => drill(p.id)} aria-expanded={open === p.id}>
							<td class="mono">{p.id}</td><td class="mono">{date(p.arrival_date)}</td><td><span class="pill">{p.status}</span></td><td class="r mono">{p.txn_count}</td><td class="r mono">{aud(p.amount_aud)}</td><td class="r mono">{open === p.id ? '−' : '+'}</td>
						</tr>
						{#if open === p.id}
							<tr>
								<td colspan="6" class="drill">
									{#if payout}
										<table class="a-table">
											<thead><tr><th>Txn<Info term="balance_txn" /></th><th>Type</th><th>Order</th><th class="r">Gross</th><th class="r">Fee</th><th class="r">Net</th></tr></thead>
											<tbody>
												{#each payout.txns as t (t.id)}
													<tr><td class="mono">{t.id}</td><td>{t.type}</td><td class="mono">{t.order_number ? `#${t.order_number}` : '—'}</td><td class="r mono">{aud(t.amount_aud)}</td><td class="r mono">{aud(t.fee_aud)}</td><td class="r mono">{aud(t.net_aud)}</td></tr>
												{/each}
											</tbody>
											<tfoot><tr><td colspan="5" class="r">Net Total</td><td class="r mono">{aud(payout.txns.reduce((s, t) => s + t.net_aud, 0))}</td></tr></tfoot>
										</table>
									{:else}<p class="label">Loading…</p>{/if}
								</td>
							</tr>
						{/if}
					{/each}
				</tbody>
			</table>
		</div>
	</section>
{/if}

<style>
	.drill {
		background: var(--grey-1);
		padding: 12px !important;
	}
</style>
