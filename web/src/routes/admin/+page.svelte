<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import TodoPanel from '$lib/admin/TodoPanel.svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import Star from '$lib/components/Star.svelte';
	import { adm, qs } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { ApiFail } from '$lib/client';
	import type { Money } from '$lib/types';
	import { page } from '$app/state';

	const expired = $derived(page.url.searchParams.get('expired') === '1');

	let { data } = $props();

	// ---- login ----
	let email = $state('');
	let password = $state('');
	let totp = $state('');
	let needTotp = $state(false);
	let err = $state<string | null>(null);
	let busy = $state(false);

	async function login(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		err = null;
		try {
			const r = await adm.post<{ totp_required?: boolean }>('/login', { email, password, totp: totp || undefined });
			if (r?.totp_required) await goto('/admin/security/totp', { invalidateAll: true });
			else await invalidateAll();
		} catch (x) {
			if (x instanceof ApiFail && x.code === 'totp_required') needTotp = true;
			// Same message for unknown user / bad password: don't leak which.
			err = x instanceof ApiFail ? (x.code === 'totp_required' ? 'Enter your authenticator code.' : x.status === 0 ? x.message : 'Invalid credentials.') : 'Error';
		} finally {
			busy = false;
		}
	}

	// ---- dashboard ----
	type Row = { channel: string; source: string; visits: number; orders: number; revenue: Money };
	type Analytics = {
		totals: { visits: number; orders: number; revenue: Money; conversion: number };
		by_channel: Row[];
		affiliates: { code: string; name: string; orders: number; revenue: Money; commission: Money }[];
	};
	const today = new Date().toISOString().slice(0, 10);
	const monthAgo = new Date(Date.now() - 30 * 864e5).toISOString().slice(0, 10);
	let from = $state(monthAgo);
	let to = $state(today);
	let stats = $state<Analytics | null>(null);
	let statsErr = $state<string | null>(null);

	$effect(() => {
		if (!data.me) return;
		const q = qs({ from, to });
		load<Analytics>(`/analytics${q}`, data.demo)
			.then((r) => (stats = r))
			.catch((e) => (statsErr = e.message));
	});

	const maxRev = $derived(stats ? Math.max(1, ...stats.by_channel.map((r) => r.revenue.amount)) : 1);
	const csv = $derived(`/api/admin/analytics.csv${qs({ from, to })}`);
</script>

{#if !data.me}
	<div class="login">
		<form onsubmit={login}>
			<span class="star"><Star /></span>
			<h1>Sign In</h1>
			{#if expired}<p class="notice" role="status">You’ve been signed out — your session expired or was ended by a superadmin. Sign in again.</p>{/if}
			<label class="field"><span>Email</span><input type="email" required autocomplete="username" bind:value={email} /></label>
			<label class="field"><span>Password</span><input type="password" required autocomplete="current-password" bind:value={password} /></label>
			{#if needTotp}
				<label class="field"><span>Authenticator Code</span><input inputmode="numeric" pattern={'[0-9]{6}'} maxlength="6" autocomplete="one-time-code" bind:value={totp} /></label>
			{/if}
			{#if err}<p class="notice err" role="alert">{err}</p>{/if}
			<button class="btn block" disabled={busy}>{busy ? 'Signing In…' : 'Sign In'}</button>
		</form>
	</div>
{:else}
	<div class="a-page">
		<header class="a-head">
			<div>
				<p class="label">Dashboard</p>
				<h1>Overview</h1>
			</div>
			<div class="a-filters" style="margin:0">
				<label class="field"><span>From</span><input type="date" bind:value={from} /></label>
				<label class="field"><span>To</span><input type="date" bind:value={to} /></label>
				<a class="btn ghost a-btn" href={csv}>Export CSV</a>
			</div>
		</header>

		{#if !data.me.totp_required}<TodoPanel demo={data.demo} />{/if}

		{#if statsErr}<p class="notice err">{statsErr}</p>{/if}
		{#if stats}
			<div class="kpis">
				<div><p class="label">Revenue</p><p class="kpi">{stats.totals.revenue.formatted}</p></div>
				<div><p class="label">Orders</p><p class="kpi">{stats.totals.orders}</p></div>
				<div><p class="label">Visits</p><p class="kpi">{stats.totals.visits.toLocaleString()}</p></div>
				<div><p class="label">Conversion<Info term="conversion" /></p><p class="kpi">{(stats.totals.conversion * 100).toFixed(2)}%</p></div>
			</div>

			<section class="a-card">
				<h2>Where Sales Come From<Info term="attribution" /></h2>
				<div class="a-scroll">
					<table class="a-table">
						<thead><tr><th>Channel<Info term="channel" /></th><th>Source<Info term="source" /></th><th class="r">Visits</th><th class="r">Orders</th><th class="r">Revenue</th><th style="width:28%"></th></tr></thead>
						<tbody>
							{#each stats.by_channel as r (r.channel + r.source)}
								<tr>
									<td>{r.channel}</td>
									<td class="mono">{r.source}</td>
									<td class="r mono">{r.visits.toLocaleString()}</td>
									<td class="r mono">{r.orders}</td>
									<td class="r mono">{r.revenue.formatted}</td>
									<td><div class="bar" class:ai={r.channel === 'AI Assistant' || r.channel === 'Agentic'} style="width:{(r.revenue.amount / maxRev) * 100}%"></div></td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</section>

			<section class="a-card" style="margin-top:20px">
				<h2>Affiliate Sales</h2>
				<div class="a-scroll">
					<table class="a-table">
						<thead><tr><th>Code</th><th>Affiliate</th><th class="r">Orders</th><th class="r">Revenue</th><th class="r">Commission<Info term="commission" /></th></tr></thead>
						<tbody>
							{#each stats.affiliates as a (a.code)}
								<tr><td class="mono">{a.code}</td><td>{a.name}</td><td class="r mono">{a.orders}</td><td class="r mono">{a.revenue.formatted}</td><td class="r mono">{a.commission.formatted}</td></tr>
							{:else}
								<tr><td colspan="5" class="a-empty">No affiliate sales in this period.</td></tr>
							{/each}
						</tbody>
					</table>
				</div>
			</section>
		{:else if !statsErr}
			<p class="label">Loading…</p>
		{/if}
	</div>
{/if}

<style>
	.login {
		min-height: 100vh;
		display: grid;
		place-items: center;
		padding: 16px;
		background: var(--grey-1);
	}
	.login form {
		width: min(380px, 100%);
		display: grid;
		gap: 16px;
		background: var(--white);
		padding: 32px;
	}
	.login .star {
		color: var(--accent);
		font-size: 24px;
	}
	.login h1 {
		font-size: 32px;
	}
	.kpis {
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		gap: 1px;
		background: var(--grey-3);
		border: 1px solid var(--grey-3);
		margin-bottom: 20px;
	}
	.kpis div {
		background: var(--white);
		padding: 18px;
	}
	.kpis p {
		margin: 0;
	}
	.kpi {
		font-family: var(--font-head);
		font-size: 32px;
		font-weight: 600;
		margin-top: 6px !important;
	}
	.bar {
		height: 8px;
		background: var(--ink);
		min-width: 2px;
	}
	.bar.ai {
		background: var(--accent);
	}
	@media (max-width: 800px) {
		.kpis {
			grid-template-columns: 1fr 1fr;
		}
	}
</style>
