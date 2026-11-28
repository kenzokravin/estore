<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import Icon from '$lib/admin/Icon.svelte';
	import SessionList, { type Sess } from '$lib/admin/SessionList.svelte';
	import { adm } from '$lib/admin/api';

	type Overview = {
		admin_sessions: number;
		customer_sessions: number;
		customers_signed_in: number;
		admins: Sess[];
		policy: { admin_session_days: number; admin_idle_minutes: number | null; customer_session_days: number; step_up_hours: number; reauth_minutes: number };
	};
	const PHRASE = { customers: 'SIGN OUT ALL CUSTOMERS', admins: 'SIGN OUT ALL ADMINS' } as const;

	let o = $state<Overview | null>(null);
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let which = $state<null | 'customers' | 'admins'>(null);
	let typed = $state('');
	let busy = $state(false);

	async function refresh() {
		try {
			o = await adm.get<Overview>('/sessions');
		} catch (e) {
			err = (e as Error).message;
		}
	}
	$effect(() => {
		refresh();
	});

	function ask(w: 'customers' | 'admins') {
		which = w;
		typed = '';
		msg = err = null;
	}
	async function run() {
		if (!which || typed.trim() !== PHRASE[which]) return;
		busy = true;
		try {
			const r = await adm.post<{ sessions: number; accounts: number }>(`/sessions/revoke-${which}`, { confirm: typed.trim() });
			msg = `Signed out ${r.sessions} session${r.sessions === 1 ? '' : 's'} across ${r.accounts} ${which === 'admins' ? 'admin' : 'customer'} account${r.accounts === 1 ? '' : 's'}.`;
			which = null;
			await refresh();
		} catch (e) {
			err = (e as Error).message;
		} finally {
			busy = false;
		}
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">System</p><h1>Sessions</h1></div>
	</header>

	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if msg}<p class="notice ok" role="status">{msg}</p>{/if}

	{#if o}
		<div class="kpis">
			<div><p class="label">Admin Sessions</p><p class="k">{o.admin_sessions}</p><p class="d">Rolling {o.policy.admin_session_days} days{o.policy.admin_idle_minutes ? ` · ${o.policy.admin_idle_minutes} min idle` : ''}</p></div>
			<div><p class="label">Customer Sessions</p><p class="k">{o.customer_sessions}</p><p class="d">{o.customers_signed_in} customers · rolling {o.policy.customer_session_days} days</p></div>
			<div><p class="label">Step-Up<Info term="session" /></p><p class="k">{o.policy.step_up_hours}h</p><p class="d">Fresh 2FA for sensitive actions</p></div>
			<div><p class="label">Customer Re-Auth</p><p class="k">{o.policy.reauth_minutes}m</p><p class="d">Before address changes and returns</p></div>
		</div>

		<div class="danger-zone">
			<section class="a-card">
				<h2>Sign Out All Customers</h2>
				<p class="t">Ends every customer session on every device. Carts are kept; customers sign in again with their password or an email link. Use after a suspected credential leak.</p>
				<div><button class="btn ghost a-btn" onclick={() => ask('customers')}><Icon name="login" size={14} />&nbsp;Sign Out All Customers</button></div>
			</section>
			<section class="a-card">
				<h2>Sign Out All Admins</h2>
				<p class="t">Ends every admin session except this one. Everyone else signs in again (password + authenticator).</p>
				<div><button class="btn ghost a-btn" onclick={() => ask('admins')}><Icon name="login" size={14} />&nbsp;Sign Out All Admins</button></div>
			</section>
		</div>

		<section class="a-card" style="margin-top:20px">
			<h2>Active Admin Sessions</h2>
			<SessionList items={o.admins} showEmail />
			<p class="t">Per-person sign-out is on each user in <a href="/admin/users">Users</a> and on customer profiles.</p>
		</section>
	{:else if !err}
		<p class="label">Loading…</p>
	{/if}
</div>

{#if which}
	<button class="a-modal-scrim" aria-label="Cancel" onclick={() => (which = null)}></button>
	<div class="a-modal" role="dialog" aria-modal="true" aria-labelledby="rv-h">
	<form class="rv" onsubmit={(e) => (e.preventDefault(), run())}>
		<h2 id="rv-h">{which === 'admins' ? 'Sign Out All Admins' : 'Sign Out All Customers'}</h2>
		<p class="t">This can’t be undone. Type <strong class="mono">{PHRASE[which]}</strong> to confirm.</p>
		<label class="field"><span>Confirmation</span><input bind:value={typed} autocomplete="off" spellcheck="false" /></label>
		<div class="acts">
			<button class="btn a-btn danger" disabled={busy || typed.trim() !== PHRASE[which]}>{busy ? 'Signing Out…' : 'Sign Out'}</button>
			<button type="button" class="btn ghost a-btn" onclick={() => (which = null)}>Cancel</button>
		</div>
	</form>
	</div>
{/if}

<style>
	.kpis .k {
		font-family: var(--font-head);
		font-weight: 600;
		font-size: 26px;
		margin-top: 6px;
	}
	.danger-zone {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 20px;
	}
	.t {
		margin: 0;
		font-size: 13px;
		color: var(--grey-2);
	}
	.t a {
		color: var(--ink);
		text-decoration: underline;
	}
	.rv {
		display: grid;
		gap: 14px;
	}
	.acts {
		display: flex;
		gap: 8px;
	}
	.danger:not(:disabled) {
		--bg: var(--danger);
		border-color: var(--danger);
	}
	@media (max-width: 800px) {
		.danger-zone {
			grid-template-columns: 1fr;
		}
	}
</style>
