<script lang="ts">
	import { adm, qs } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { aud, num, date } from '$lib/admin/fmt';

	let { data } = $props();

	type A = {
		id: string;
		name: string;
		email: string;
		code: string;
		status: 'pending' | 'approved' | 'rejected';
		platform: string;
		handle: string;
		discount_pct: number;
		commission_pct: number;
		clicks: number;
		orders: number;
		revenue_aud: number;
		pending_aud: number;
		payable_aud: number;
		paid_aud: number;
	};
	type Com = { order_number: string; at: string; amount_aud: number; status: 'pending' | 'payable' | 'paid' | 'reversed' };

	let rows = $state<A[]>([]);
	let status = $state('');
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let open = $state<string | null>(null);
	let coms = $state<Com[]>([]);
	let tick = $state(0);
	const period = new Date(new Date().getFullYear(), new Date().getMonth() - 1, 1).toISOString().slice(0, 7);

	$effect(() => {
		void tick;
		load<{ items: A[] }>(`/affiliates${qs({ status })}`, data.demo)
			.then((r) => (rows = status ? r.items.filter((a) => a.status === status) : r.items))
			.catch((e) => (err = e.message));
	});

	async function update(a: A, patch: Partial<A>) {
		err = null;
		try {
			await adm.put(`/affiliates/${a.id}`, patch);
			Object.assign(a, patch);
			msg = `${a.name} updated`;
		} catch (x) {
			err = (x as Error).message;
		}
	}
	async function toggle(a: A) {
		if (open === a.id) return (open = null);
		open = a.id;
		coms = (await load<{ items: Com[] }>(`/affiliates/${a.id}/commissions`, data.demo).catch(() => ({ items: [] }))).items;
	}
	async function markPaid() {
		if (!confirm(`Mark all payable commissions for ${period} as paid? Do this after the bank transfers have gone out.`)) return;
		try {
			await adm.post('/affiliates/payouts/mark-paid', { period });
			msg = `Payouts for ${period} marked paid`;
			tick++;
		} catch (x) {
			err = (x as Error).message;
		}
	}
	const payableTotal = $derived(rows.reduce((s, a) => s + a.payable_aud, 0));
</script>

<div class="a-page wide">
	<header class="a-head">
		<div><p class="label">Partners</p><h1>Affiliates</h1></div>
		<div class="actions">
			<a class="btn ghost a-btn" href="/api/admin/affiliates/payouts.csv{qs({ period })}">Payout CSV ({period})</a>
			<button class="btn a-btn" onclick={markPaid}>Mark {period} Paid</button>
		</div>
	</header>
	<p class="notice">Commission is held 30 days (return window), then becomes payable. Payable now: <strong class="mono">{aud(payableTotal)}</strong>. Refunds reverse commission automatically.</p>
	<div class="chips" style="margin-top:16px">
		{#each [['', 'All'], ['pending', 'Pending'], ['approved', 'Approved'], ['rejected', 'Rejected']] as [v, l] (v)}<button class:on={status === v} onclick={() => (status = v)}>{l}</button>{/each}
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}
	{#if msg}<p class="notice ok">{msg}</p>{/if}
	<div class="scroll">
		<table class="a-table">
			<thead><tr><th>Affiliate</th><th>Code</th><th>Status</th><th class="r">Buyer %</th><th class="r">Commission %</th><th class="r">Clicks</th><th class="r">Orders</th><th class="r">Revenue</th><th class="r">Pending</th><th class="r">Payable</th><th class="r">Paid</th><th></th></tr></thead>
			<tbody>
				{#each rows as a (a.id)}
					<tr>
						<td>{a.name}<br /><span class="label">{a.platform} · {a.handle}</span></td>
						<td class="mono">{a.code}</td>
						<td><span class="pill" class:on={a.status === 'approved'} class:draft={a.status === 'pending'}>{a.status}</span></td>
						<td class="r"><input class="cell n" type="number" min="0" max="50" value={a.discount_pct} onchange={(e) => update(a, { discount_pct: Number(e.currentTarget.value) })} aria-label="Buyer discount for {a.code}" /></td>
						<td class="r"><input class="cell n" type="number" min="0" max="50" value={a.commission_pct} onchange={(e) => update(a, { commission_pct: Number(e.currentTarget.value) })} aria-label="Commission for {a.code}" /></td>
						<td class="r mono">{num(a.clicks)}</td>
						<td class="r mono">{num(a.orders)}</td>
						<td class="r mono">{aud(a.revenue_aud)}</td>
						<td class="r mono">{aud(a.pending_aud)}</td>
						<td class="r mono">{aud(a.payable_aud)}</td>
						<td class="r mono">{aud(a.paid_aud)}</td>
						<td class="r nowrap">
							{#if a.status === 'pending'}
								<button class="btn a-btn" onclick={() => update(a, { status: 'approved' })}>Approve</button>
								<button class="btn ghost a-btn" onclick={() => update(a, { status: 'rejected' })}>Reject</button>
							{:else}
								<button class="btn ghost a-btn" onclick={() => toggle(a)} aria-expanded={open === a.id}>Commissions</button>
							{/if}
						</td>
					</tr>
					{#if open === a.id}
						<tr>
							<td colspan="12" class="drill">
								<table class="a-table">
									<thead><tr><th>Order</th><th>Date</th><th>Status</th><th class="r">Commission</th></tr></thead>
									<tbody>
										{#each coms as c (c.order_number)}<tr><td class="mono">#{c.order_number}</td><td class="mono">{date(c.at)}</td><td><span class="pill" class:on={c.status === 'paid'} class:off={c.status === 'reversed'}>{c.status}</span></td><td class="r mono">{aud(c.amount_aud)}</td></tr>{/each}
									</tbody>
								</table>
							</td>
						</tr>
					{/if}
				{/each}
			</tbody>
		</table>
	</div>
</div>

<style>
	.wide {
		max-width: 1440px;
	}
	.scroll {
		overflow-x: auto;
	}
	.n {
		max-width: 64px;
		text-align: right;
	}
	.nowrap {
		white-space: nowrap;
	}
	.drill {
		background: var(--grey-1);
		padding: 12px !important;
	}
</style>
