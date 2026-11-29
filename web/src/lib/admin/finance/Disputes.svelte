<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { load } from '../mock';
	import { aud, dt } from '../fmt';

	let { demo }: { demo: boolean } = $props();
	type D = { id: string; order_number: string; amount_aud: number; reason: string; status: string; evidence_due_by: string; created: string };
	let items = $state<D[]>([]);
	let err = $state<string | null>(null);
	$effect(() => {
		load<{ items: D[] }>('/finance/disputes', demo)
			.then((x) => (items = x.items))
			.catch((e) => (err = e.message));
	});
	const OPEN = ['needs_response', 'warning_needs_response', 'under_review'];
	const daysLeft = (iso: string) => Math.ceil((new Date(iso).getTime() - Date.now()) / 864e5);
	const urgent = $derived(items.filter((d) => d.status.includes('needs_response') && daysLeft(d.evidence_due_by) <= 3));
</script>

{#if err}<p class="notice err">{err}</p>{/if}
{#if urgent.length}
	<p class="notice err" role="alert">{urgent.length} dispute{urgent.length === 1 ? '' : 's'} need evidence within 3 days. Respond in the Stripe dashboard.</p>
{/if}
<div class="a-scroll">
	<table class="a-table" style="margin-top:12px">
		<thead><tr><th>Dispute<Info term="dispute" /></th><th>Order</th><th>Reason</th><th>Status</th><th>Evidence Due<Info term="evidence_due" /></th><th class="r">Amount</th></tr></thead>
		<tbody>
			{#each items as d (d.id)}
				{@const left = daysLeft(d.evidence_due_by)}
				<tr class:loss={d.status.includes('needs_response') && left <= 3}>
					<td class="mono"><a href="https://dashboard.stripe.com/disputes/{d.id}" target="_blank" rel="noopener">{d.id}</a></td>
					<td class="mono"><a href="/admin/orders/{d.order_number}">#{d.order_number}</a></td>
					<td>{d.reason.replace(/_/g, ' ')}</td>
					<td><span class="pill" class:on={!OPEN.includes(d.status)}>{d.status.replace(/_/g, ' ')}</span></td>
					<td class="mono">{OPEN.includes(d.status) ? `${dt(d.evidence_due_by)} (${left}d)` : '—'}</td>
					<td class="r mono">{aud(d.amount_aud)}</td>
				</tr>
			{:else}
				<tr><td colspan="6" class="a-empty">No disputes.</td></tr>
			{/each}
		</tbody>
	</table>
</div>
