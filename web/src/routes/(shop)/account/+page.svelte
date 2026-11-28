<script lang="ts">
	import { onMount } from 'svelte';
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import { call, ApiFail } from '$lib/client';
	import { cart } from '$lib/cart.svelte';
	import type { Money } from '$lib/types';

	type Me = {
		id: string;
		email: string;
		name: string | null;
		org: { id: string; name: string; role: string } | null;
		affiliate: { code: string; status: string } | null;
	};
	type Order = { id: string; number: string; placed_at: string; status: string; total: Money; items: number; tracking: string | null };
	type Ret = { id: string; order_number: number | string; status: string; reason: string | null; created_at: string };

	let me = $state<Me | null>(null);
	let orders = $state<Order[]>([]);
	let returns = $state<Ret[]>([]);
	let returning = $state<Order | null>(null);
	let returnReason = $state('');
	// S21: returns need a password (or email-link) proof from the last 15 minutes.
	let needReauth = $state(false);
	let reauthPw = $state('');
	let returnMsg = $state<string | null>(null);
	let loading = $state(true);
	let tab = $state<'login' | 'register' | 'magic'>('login');
	let email = $state('');
	let password = $state('');
	let name = $state('');
	let msg = $state<{ ok: boolean; text: string } | null>(null);
	let busy = $state(false);

	async function refresh() {
		loading = true;
		try {
			me = await call<Me>('GET', '/api/account/me');
			orders = (await call<{ items: Order[] }>('GET', '/api/account/orders')).items;
			returns = (await call<{ items: Ret[] }>('GET', '/api/account/returns').catch(() => ({ items: [] as Ret[] }))).items;
		} catch {
			me = null;
		} finally {
			loading = false;
		}
	}
	onMount(refresh);

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		msg = null;
		try {
			if (tab === 'magic') {
				await call('POST', '/api/account/magic-link', { email });
				msg = { ok: true, text: 'Check your inbox for a sign-in link.' };
			} else {
				await call('POST', `/api/account/${tab}`, tab === 'register' ? { email, password, name } : { email, password });
				await refresh();
			}
		} catch (err) {
			msg = { ok: false, text: err instanceof ApiFail ? err.message : 'Something went wrong.' };
		} finally {
			busy = false;
		}
	}

	const RETURNABLE = ['paid', 'shipped', 'delivered'];
	const returnFor = (o: Order) => returns.find((r) => String(r.order_number) === String(o.number));
	const RET_LABEL: Record<string, string> = { requested: 'Return Requested', pending: 'Pending Review', approved: 'Approved', received: 'Received', refunded: 'Refunded', processed: 'Refunded', rejected: 'Declined' };
	async function requestReturn(e: SubmitEvent) {
		e.preventDefault();
		if (!returning) return;
		try {
			// Whole-order return; per-line returns need order_item ids from the api.
			await call('POST', '/api/account/returns', { order_id: returning.id, items: [], reason: returnReason });
			returnMsg = `Return requested for #${returning.number}. We'll email you a return label once it's reviewed.`;
			returning = null;
			returnReason = '';
			returns = (await call<{ items: Ret[] }>('GET', '/api/account/returns')).items;
		} catch (err) {
			if (err instanceof ApiFail && err.code === 'reauth_required') {
				needReauth = true;
				returnMsg = null;
				return;
			}
			returnMsg = err instanceof ApiFail ? err.message : 'Could not request a return.';
		}
	}
	async function reauth(e: SubmitEvent) {
		e.preventDefault();
		try {
			await call('POST', '/api/account/reauth', { password: reauthPw });
			needReauth = false;
			reauthPw = '';
			await requestReturn(new SubmitEvent('submit'));
		} catch (err) {
			if (err instanceof ApiFail && err.code === 'use_magic_link' && me) {
				await call('POST', '/api/account/magic-link', { email: me.email, next: '/account' }).catch(() => {});
				returnMsg = 'We’ve emailed you a sign-in link — open it, then request the return again.';
				needReauth = false;
			} else returnMsg = err instanceof ApiFail ? err.message : 'Something went wrong.';
		}
	}

	// PLAN 53: Buy Again → every still-available line goes into the cart; the rest are listed.
	let againMsg = $state<{ ok: boolean; text: string } | null>(null);
	let againBusy = $state<string | null>(null);
	async function buyAgain(o: Order) {
		againBusy = o.id;
		againMsg = null;
		try {
			const r = await call<{ cart: import('$lib/types').Cart; added: number; skipped: { title: string; reason: string }[] }>(
				'POST',
				`/api/account/orders/${o.id}/buy-again`
			);
			cart.cart = r.cart;
			if (r.added) cart.open = true;
			const skipped = r.skipped.map((s) => `${s.title} (${s.reason.toLowerCase()})`).join(', ');
			againMsg = r.added
				? { ok: true, text: `Added ${r.added} item${r.added === 1 ? '' : 's'} from #${o.number} to your bag.${skipped ? ` Not added: ${skipped}.` : ''}` }
				: { ok: false, text: `Nothing from #${o.number} is available right now${skipped ? `: ${skipped}` : ''}.` };
		} catch (err) {
			againMsg = { ok: false, text: err instanceof ApiFail ? err.message : 'Could not add those items.' };
		} finally {
			againBusy = null;
		}
	}

	async function logout() {
		await call('POST', '/api/account/logout').catch(() => {});
		me = null;
	}
</script>

<Seo title="Account" noindex />

<PageHead kicker="Account" title={me ? `Hi${me.name ? ', ' + me.name.split(' ')[0] : ''}` : 'Sign In'} />

<div class="wrap">
	{#if loading}
		<p class="label">Loading…</p>
	{:else if me}
		<div class="dash">
			<section>
				<h2 class="h">Orders</h2>
				{#if orders.length}
					<table>
						<thead class="label"><tr><th>Order</th><th>Date</th><th>Status</th><th class="r">Total</th><th></th></tr></thead>
						<tbody>
							{#each orders as o (o.number)}
								<tr>
									<td class="mono">#{o.number}</td>
									<td>{new Date(o.placed_at).toLocaleDateString('en-AU')}</td>
									<td><span class="label">{o.status}</span>{#if o.tracking}<br /><span class="mono small">{o.tracking}</span>{/if}</td>
									<td class="r mono">{o.total.formatted}</td>
									<td class="r acts">
										{#if !['pending', 'pending_invoice', 'failed'].includes(o.status)}<button class="link label" disabled={againBusy === o.id} onclick={() => buyAgain(o)}>{againBusy === o.id ? 'Adding…' : 'Buy Again'}</button>{/if}
										{#if returnFor(o)}<span class="label">{RET_LABEL[returnFor(o)!.status] ?? returnFor(o)!.status}</span>
										{:else if RETURNABLE.includes(o.status)}<button class="link label" onclick={() => (returning = o)}>Return</button>{/if}
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
					{#if againMsg}<p class="notice" class:ok={againMsg.ok} class:err={!againMsg.ok} role="status">{againMsg.text}</p>{/if}
					{#if returnMsg}<p class="notice ok" role="status">{returnMsg}</p>{/if}
					{#if returning}
						<form class="ret" onsubmit={requestReturn}>
							<p><strong>Return order #{returning.number}</strong> — unworn items within 30 days. Refunds go back to your original payment method once we receive the items.</p>
							<label class="field"><span>Reason</span><select required bind:value={returnReason}><option value="" disabled>Select…</option><option>Wrong size</option><option>Not as described</option><option>Faulty</option><option>Changed my mind</option></select></label>
							<div class="retrow"><button class="btn">Request Return</button><button type="button" class="btn ghost" onclick={() => (returning = null)}>Cancel</button></div>
						</form>
						{#if needReauth}
							<form class="ret" onsubmit={reauth}>
								<p><strong>Confirm it’s you.</strong> For your security, enter your password to continue.</p>
								<label class="field"><span>Password</span><input type="password" autocomplete="current-password" required bind:value={reauthPw} /></label>
								<div class="retrow"><button class="btn">Confirm</button></div>
							</form>
						{/if}
					{/if}
				{:else}
					<p class="muted">No orders yet. <a href="/shop">Start shopping</a>.</p>
				{/if}
			</section>
			<aside>
				<div class="card">
					<p class="label">Signed In As</p>
					<p>{me.email}</p>
					<button class="btn ghost" onclick={logout}>Sign Out</button>
				</div>
				<div class="card">
					<p class="label">Payment Methods</p>
					<p>Cards saved at checkout for faster paying.</p>
					<a class="btn ghost" href="/account/payment-methods">Manage</a>
				</div>
				{#if me.org}
					<div class="card">
						<p class="label">Commercial Account</p>
						<p><strong>{me.org.name}</strong> · {me.org.role}</p>
						<a class="btn" href="/account/operator">Bulk Order</a>
					</div>
				{/if}
				{#if me.affiliate}
					<div class="card">
						<p class="label">Affiliate · {me.affiliate.status}</p>
						<p class="mono">{me.affiliate.code}</p>
						<a class="btn ghost" href="/account/affiliate">Dashboard</a>
					</div>
				{/if}
			</aside>
		</div>
	{:else}
		<div class="auth">
			<div class="tabs" role="tablist">
				<button role="tab" aria-selected={tab === 'login'} class:on={tab === 'login'} onclick={() => (tab = 'login')}>Sign In</button>
				<button role="tab" aria-selected={tab === 'register'} class:on={tab === 'register'} onclick={() => (tab = 'register')}>Create Account</button>
				<button role="tab" aria-selected={tab === 'magic'} class:on={tab === 'magic'} onclick={() => (tab = 'magic')}>Email Link</button>
			</div>
			<form onsubmit={submit} class="form">
				{#if tab === 'register'}
					<label class="field"><span>Name</span><input bind:value={name} autocomplete="name" /></label>
				{/if}
				<label class="field"><span>Email</span><input type="email" required bind:value={email} autocomplete="email" /></label>
				{#if tab !== 'magic'}
					<label class="field">
						<span>Password</span>
						<input type="password" required minlength="10" bind:value={password} autocomplete={tab === 'register' ? 'new-password' : 'current-password'} />
					</label>
				{/if}
				{#if msg}<p class="notice" class:ok={msg.ok} class:err={!msg.ok} role="status">{msg.text}</p>{/if}
				<button class="btn block" disabled={busy}>
					{busy ? 'Please Wait…' : tab === 'login' ? 'Sign In' : tab === 'register' ? 'Create Account' : 'Send Link'}
				</button>
			</form>
			<p class="muted">Checking out as a guest? No account needed.</p>
		</div>
	{/if}
</div>

<style>
	.auth {
		max-width: 460px;
		border-top: var(--rule-ink);
		padding-top: 24px;
	}
	.tabs {
		display: flex;
		gap: 4px;
		margin-bottom: 24px;
	}
	.tabs button {
		flex: 1;
		height: 40px;
		border: var(--rule);
		background: var(--white);
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		cursor: pointer;
		transition:
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	.tabs .on {
		background: var(--ink);
		color: var(--white);
		border-color: var(--ink);
	}
	.form {
		display: grid;
		gap: 16px;
	}
	.muted {
		color: var(--grey-2);
		font-size: 14px;
		margin-top: 20px;
	}
	.muted a {
		color: var(--ink);
		text-decoration: underline;
	}
	.dash {
		display: grid;
		grid-template-columns: 1fr 320px;
		gap: 48px;
		border-top: var(--rule-ink);
		padding-top: 24px;
	}
	.dash h2 {
		font-size: 24px;
		margin-bottom: 16px;
	}
	table {
		width: 100%;
		border-collapse: collapse;
	}
	th,
	td {
		text-align: left;
		padding: 12px 8px 12px 0;
		border-bottom: var(--rule);
		font-weight: 400;
	}
	.r {
		text-align: right;
	}
	.link {
		border: 0;
		background: none;
		padding: 0;
		cursor: pointer;
		text-decoration: underline;
		color: var(--ink);
	}
	.acts {
		white-space: nowrap;
	}
	.acts .link + .label {
		margin-left: 12px;
	}
	.link:disabled {
		opacity: 0.5;
		cursor: wait;
	}
	.ret {
		margin-top: 20px;
		padding: 20px;
		background: var(--grey-1);
		display: grid;
		gap: 14px;
	}
	.ret p {
		margin: 0;
	}
	.retrow {
		display: flex;
		gap: 8px;
	}
	.small {
		font-size: 11px;
	}
	aside {
		display: grid;
		gap: 16px;
		align-content: start;
	}
	.card {
		background: var(--grey-1);
		padding: 20px;
		display: grid;
		gap: 10px;
		justify-items: start;
	}
	.card p {
		margin: 0;
	}
	@media (max-width: 800px) {
		.dash {
			grid-template-columns: 1fr;
		}
	}
</style>
