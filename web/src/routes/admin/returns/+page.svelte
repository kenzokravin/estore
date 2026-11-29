<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { adm, qs } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { aud, dt } from '$lib/admin/fmt';

	let { data } = $props();

	type R = {
		id: string;
		order_id: string;
		order_number: string;
		customer_email: string;
		amount_aud: number;
		reason: string;
		status: 'pending' | 'approved' | 'rejected' | 'processed';
		requested_at: string;
		requested_by: string;
		needs_approval: boolean;
		repeat_flag: boolean;
	};
	let rows = $state<R[]>([]);
	let max = $state(0);
	let status = $state('pending');
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let rejecting = $state<R | null>(null);
	let note = $state('');
	let tick = $state(0);

	const owner = $derived(data.me?.role === 'superadmin');

	$effect(() => {
		void tick;
		load<{ items: R[]; auto_approve_max_aud: number }>(`/returns${qs({ status })}`, data.demo)
			.then((r) => ((rows = status ? r.items.filter((x) => x.status === status) : r.items), (max = r.auto_approve_max_aud)))
			.catch((e) => (err = e.message));
	});

	async function approve(r: R) {
		if (!confirm(`Approve and refund ${aud(r.amount_aud)} for order #${r.order_number} via Stripe?`)) return;
		try {
			await adm.post(`/returns/${r.id}/approve`, {});
			msg = `Refund approved for #${r.order_number}`;
			tick++;
		} catch (x) {
			err = (x as Error).message;
		}
	}
	async function reject(e: SubmitEvent) {
		e.preventDefault();
		if (!rejecting) return;
		try {
			await adm.post(`/returns/${rejecting.id}/reject`, { note });
			msg = `Rejected #${rejecting.order_number}`;
			rejecting = null;
			note = '';
			tick++;
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

<div class="a-page">
	<header class="a-head"><div><p class="label">Sell</p><h1>Returns & Refunds</h1></div></header>
	<p class="notice">Refunds up to <strong class="mono">{aud(max)}</strong><Info term="refund_threshold" /> can be approved by any admin. Above that, or for customers flagged for repeat refunds<Info term="refund_repeat" />, a superadmin must approve. Change thresholds in Settings.</p>
	<div class="chips" style="margin-top:16px">
		{#each [['pending', 'Pending'], ['approved', 'Approved'], ['processed', 'Processed'], ['rejected', 'Rejected'], ['', 'All']] as [v, l] (v)}<button class:on={status === v} onclick={() => (status = v)}>{l}</button>{/each}
	</div>
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if msg}<p class="notice ok" role="status">{msg}</p>{/if}
	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>Order</th><th>Customer</th><th>Reason</th><th>Requested</th><th class="r">Amount</th><th>Status</th><th></th></tr></thead>
			<tbody>
				{#each rows as r (r.id)}
					{@const locked = r.needs_approval && !owner}
					<tr class:thin={r.needs_approval}>
						<td class="mono"><a href="/admin/orders/{r.order_id}">#{r.order_number}</a></td>
						<td>{r.customer_email}{#if r.repeat_flag}<br /><span class="flag thin">Repeat refunds</span>{/if}</td>
						<td>{r.reason}</td>
						<td class="mono">{dt(r.requested_at)}<br /><span class="label">{r.requested_by}</span></td>
						<td class="r mono">{aud(r.amount_aud)}</td>
						<td><span class="pill" class:on={r.status === 'processed'}>{r.status}</span>{#if r.needs_approval}<br /><span class="label">Superadmin approval</span>{/if}</td>
						<td class="r nowrap">
							{#if r.status === 'pending'}
								<button class="btn a-btn" disabled={locked} title={locked ? 'Needs superadmin approval' : ''} onclick={() => approve(r)}>Approve</button>
								<button class="btn ghost a-btn" onclick={() => (rejecting = r)}>Reject</button>
							{/if}
						</td>
					</tr>
				{:else}
					<tr><td colspan="7" class="a-empty">Nothing here.</td></tr>
				{/each}
			</tbody>
		</table>
	</div>
</div>

{#if rejecting}
	<div class="a-modal-scrim" onclick={() => (rejecting = null)} role="presentation"></div>
	<div class="a-modal" role="dialog" aria-modal="true" aria-labelledby="rj">
	<form class="inner" onsubmit={reject}>
		<h2 id="rj">Reject #{rejecting.order_number}</h2>
		<label class="field"><span>Reason (sent to customer)</span><textarea required bind:value={note} style="min-height:100px"></textarea></label>
		<div class="row"><button type="button" class="btn ghost" onclick={() => (rejecting = null)}>Cancel</button><button class="btn">Reject Request</button></div>
	</form>
	</div>
{/if}

<style>
	.nowrap {
		white-space: nowrap;
	}
	.inner {
		display: grid;
		gap: 14px;
	}
	.row {
		display: flex;
		justify-content: space-between;
	}
</style>
