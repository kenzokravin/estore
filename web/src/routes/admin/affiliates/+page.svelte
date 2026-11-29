<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { adm, qs } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { aud, num, date } from '$lib/admin/fmt';
	import SocialLinks, { type Socials } from '$lib/components/SocialLinks.svelte';
	import { isSuper } from '$lib/admin/roles';

	let { data } = $props();

	type A = {
		id: string;
		name: string;
		email: string;
		code: string;
		status: 'pending' | 'approved' | 'rejected';
		socials: Socials;
		discount_pct: number;
		commission_pct: number;
		clicks: number;
		orders: number;
		revenue_aud: number;
		pending_aud: number;
		payable_aud: number;
		paid_aud: number;
	};
	type Flag = {
		id: string;
		name: string;
		email: string;
		code: string;
		status: string;
		orders: number;
		refunded: number;
		refund_rate_pct: number;
		same_network_orders: number;
		same_domain_orders: number;
		self_referral_blocked: number;
		reasons: ('refund_rate' | 'same_network' | 'same_email_domain' | 'self_referral')[];
	};
	const REASON: Record<Flag['reasons'][number], string> = {
		refund_rate: 'Refund Rate',
		same_network: 'Same Network',
		same_email_domain: 'Same Email Domain',
		self_referral: 'Self-Referral'
	};
	type Com = { order_number: string; at: string; amount_aud: number; status: 'pending' | 'payable' | 'paid' | 'reversed' };

	let rows = $state<A[]>([]);
	let status = $state('');
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let open = $state<string | null>(null);
	let coms = $state<Com[]>([]);
	let tick = $state(0);
	let tab = $state<'list' | 'flags'>('list');
	let flags = $state<Flag[] | null>(null);
	const period = new Date(new Date().getFullYear(), new Date().getMonth() - 1, 1).toISOString().slice(0, 7);

	$effect(() => {
		void tick;
		load<{ items: A[] }>(`/affiliates${qs({ status })}`, data.demo)
			.then((r) => (rows = status ? r.items.filter((a) => a.status === status) : r.items))
			.catch((e) => (err = e.message));
	});

	$effect(() => {
		if (tab !== 'flags') return;
		void tick;
		flags = null;
		load<{ items: Flag[] }>('/affiliates/flags', data.demo)
			.then((r) => (flags = r.items))
			.catch((e) => {
				flags = [];
				err = e.message;
			});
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
		{#if isSuper(data.me?.role)}
			<div class="actions">
				<a class="btn ghost a-btn" href="/api/admin/affiliates/payouts.csv{qs({ period })}">Payout CSV ({period})</a>
				<button class="btn a-btn" onclick={markPaid}>Mark {period} Paid</button>
			</div>
		{/if}
	</header>
	<p class="notice">Commission is held 30 days (return window)<Info term="commission_hold" />, then becomes payable. Payable now: <strong class="mono">{aud(payableTotal)}</strong>. Refunds reverse commission automatically.</p>
	<div class="chips" style="margin-top:16px">
		{#each [['', 'All'], ['pending', 'Pending'], ['approved', 'Approved'], ['rejected', 'Rejected']] as [v, l] (v)}<button class:on={tab === 'list' && status === v} onclick={() => ((tab = 'list'), (status = v))}>{l}</button>{/each}
		<button class:on={tab === 'flags'} onclick={() => (tab = 'flags')}>Flags{flags?.length ? ` · ${flags.length}` : ''}</button>
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}
	{#if msg}<p class="notice ok">{msg}</p>{/if}
	{#if tab === 'flags'}
		<p class="hint">Fraud signals<Info term="affiliate_flags" /> (SECURITY S3): refund rate over 30% on 5+ orders, referred orders from the affiliate's own network (/24) or own email domain (webmail ignored), and blocked self-referrals. Review before paying out.</p>
		<div class="scroll">
			<table class="a-table">
				<thead><tr><th>Affiliate</th><th>Code</th><th>Status</th><th>Signals<Info term="affiliate_flags" /></th><th class="r">Orders</th><th class="r">Refunded</th><th class="r">Refund Rate</th><th class="r">Same Network<Info term="same_network" /></th><th class="r">Same Domain</th><th class="r">Self-Referrals Blocked<Info term="self_referral" /></th></tr></thead>
				<tbody>
					{#if flags === null}
						<tr><td colspan="10" class="label">Loading…</td></tr>
					{:else}
						{#each flags as f (f.id)}
							<tr>
								<td>{f.name}<br /><span class="label">{f.email}</span></td>
								<td class="mono">{f.code}</td>
								<td><span class="pill" class:on={f.status === 'approved'} class:draft={f.status === 'pending'}>{f.status}</span></td>
								<td>{#each f.reasons as r (r)}<span class="pill off sig">{REASON[r] ?? r}</span>{/each}</td>
								<td class="r mono">{num(f.orders)}</td>
								<td class="r mono">{num(f.refunded)}</td>
								<td class="r mono" class:bad={f.reasons.includes('refund_rate')}>{f.refund_rate_pct}%</td>
								<td class="r mono" class:bad={f.same_network_orders > 0}>{num(f.same_network_orders)}</td>
								<td class="r mono" class:bad={f.same_domain_orders > 0}>{num(f.same_domain_orders)}</td>
								<td class="r mono" class:bad={f.self_referral_blocked > 0}>{num(f.self_referral_blocked)}</td>
							</tr>
						{:else}
							<tr><td colspan="10" class="label">No affiliates flagged.</td></tr>
						{/each}
					{/if}
				</tbody>
			</table>
		</div>
	{:else}
	<div class="scroll">
		<table class="a-table">
			<thead><tr><th>Affiliate</th><th>Socials<Info term="socials" /></th><th>Code</th><th>Status</th><th class="r">Buyer %<Info term="buyer_discount" /></th><th class="r">Commission %<Info term="commission" /></th><th class="r">Clicks</th><th class="r">Orders</th><th class="r">Revenue</th><th class="r">Pending<Info term="commission_hold" /></th><th class="r">Payable</th><th class="r">Paid</th><th></th></tr></thead>
			<tbody>
				{#each rows as a (a.id)}
					<tr>
						<td><a class="nm" href="/admin/affiliates/{a.id}">{a.name}</a><br /><span class="label">{a.email}</span></td>
						<td class="nowrap"><SocialLinks socials={a.socials} />{#if !a.socials || !Object.keys(a.socials).filter((k) => k !== 'followers').length}<span class="label">—</span>{/if}</td>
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
							<td colspan="13" class="drill">
								<div class="a-scroll">
									<table class="a-table">
										<thead><tr><th>Order</th><th>Date</th><th>Status</th><th class="r">Commission</th></tr></thead>
										<tbody>
											{#each coms as c (c.order_number)}<tr><td class="mono">#{c.order_number}</td><td class="mono">{date(c.at)}</td><td><span class="pill" class:on={c.status === 'paid'} class:off={c.status === 'reversed'}>{c.status}</span></td><td class="r mono">{aud(c.amount_aud)}</td></tr>{/each}
										</tbody>
									</table>
								</div>
							</td>
						</tr>
					{/if}
				{/each}
			</tbody>
		</table>
	</div>
	{/if}
</div>

<style>
	.hint {
		font-size: 13px;
		color: var(--grey-2);
		margin: 12px 0;
	}
	.sig {
		margin-right: 4px;
	}
	.bad {
		font-weight: 700;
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
	.nm {
		font-weight: 500;
	}
	.nm:hover {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.drill {
		background: var(--grey-1);
		padding: 12px !important;
	}
</style>
