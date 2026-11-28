<script lang="ts">
	import { onMount } from 'svelte';
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import { call } from '$lib/client';
	import { SITE } from '$lib/site';
	import type { Money } from '$lib/types';

	type Dash = {
		code: string;
		discount_percent: number;
		commission_percent: number;
		clicks: number;
		orders: number;
		revenue: Money;
		pending: Money;
		payable: Money;
		paid: Money;
		payouts: { period: string; amount: Money; paid_at: string | null }[];
	};

	let d = $state<Dash | null>(null);
	let err = $state<string | null>(null);
	let copied = $state(false);

	onMount(async () => {
		try {
			d = await call<Dash>('GET', '/api/affiliate/me');
		} catch {
			err = 'Sign in with an approved affiliate account to see your dashboard.';
		}
	});

	const link = $derived(d ? `${SITE.url}/?ref=${d.code}` : '');
	async function copy() {
		try {
			await navigator.clipboard.writeText(link);
			copied = true;
			setTimeout(() => (copied = false), 1500);
		} catch {
			/* clipboard blocked */
		}
	}
</script>

<Seo title="Affiliate Dashboard" noindex />

<PageHead kicker="Affiliate" title="Dashboard" />

<div class="wrap">
	{#if err}<p class="notice err">{err} <a href="/account">Sign In</a></p>{/if}
	{#if d}
		<div class="share">
			<div><p class="label">Your Code</p><p class="code mono">{d.code}</p><p class="hint">{d.discount_percent}% off for your audience · {d.commission_percent}% commission for you</p></div>
			<div class="lnk">
				<p class="label">Your Link</p>
				<div class="row"><input class="input mono" readonly value={link} /><button class="btn" onclick={copy}>{copied ? 'Copied' : 'Copy'}</button></div>
			</div>
		</div>
		<div class="kpis">
			<div><p class="label">Clicks</p><p class="k">{d.clicks}</p></div>
			<div><p class="label">Orders</p><p class="k">{d.orders}</p></div>
			<div><p class="label">Sales</p><p class="k">{d.revenue.formatted}</p></div>
			<div><p class="label">Pending (30-day hold)</p><p class="k">{d.pending.formatted}</p></div>
			<div><p class="label">Payable</p><p class="k">{d.payable.formatted}</p></div>
			<div><p class="label">Paid To Date</p><p class="k">{d.paid.formatted}</p></div>
		</div>
		<h2 class="h">Payouts</h2>
		<table>
			<thead class="label"><tr><th>Period</th><th>Amount</th><th>Status</th></tr></thead>
			<tbody>
				{#each d.payouts as p (p.period)}
					<tr><td class="mono">{p.period}</td><td class="mono">{p.amount.formatted}</td><td class="label">{p.paid_at ? `Paid ${new Date(p.paid_at).toLocaleDateString('en-AU')}` : 'Pending'}</td></tr>
				{:else}
					<tr><td colspan="3" class="hint">No payouts yet.</td></tr>
				{/each}
			</tbody>
		</table>
	{/if}
</div>

<style>
	.share {
		display: grid;
		grid-template-columns: 1fr 2fr;
		gap: 32px;
		border-top: var(--rule-ink);
		padding: 24px 0;
	}
	.code {
		font-size: 32px;
		margin: 6px 0;
	}
	.row {
		display: flex;
		gap: 6px;
		margin-top: 6px;
	}
	.hint {
		color: var(--grey-2);
		font-size: 13px;
	}
	.kpis {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 1px;
		background: var(--grey-3);
		border: 1px solid var(--grey-3);
		margin-bottom: 40px;
	}
	.kpis div {
		background: var(--white);
		padding: 18px;
	}
	.kpis p {
		margin: 0;
	}
	.k {
		font-family: var(--font-head);
		font-weight: 600;
		font-size: 28px;
		margin-top: 6px !important;
	}
	.h {
		font-size: 24px;
		margin-bottom: 12px;
	}
	table {
		width: 100%;
		border-collapse: collapse;
	}
	th,
	td {
		text-align: left;
		font-weight: 400;
		padding: 10px 0;
		border-bottom: var(--rule);
	}
	.notice a {
		text-decoration: underline;
	}
	@media (max-width: 700px) {
		.share {
			grid-template-columns: 1fr;
		}
		.kpis {
			grid-template-columns: 1fr 1fr;
		}
	}
</style>
