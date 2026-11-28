<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import Icon from '$lib/admin/Icon.svelte';
	import { adm } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { ROLE_LABEL, type Role } from '$lib/admin/roles';
	import SessionList, { type Sess } from '$lib/admin/SessionList.svelte';

	let { data } = $props();

	type U = {
		id: string;
		email: string;
		name: string | null;
		role: Role;
		status: 'invited' | 'active' | 'deactivated';
		totp_enabled: boolean;
		last_login_at: string | null;
		last_active_at: string | null;
		created_at: string;
		invite_expires_at: string | null;
		invited_by: string | null;
		sessions: number;
	};

	let rows = $state<U[]>([]);
	let me = $state<string | null>(null);
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let loaded = $state(false);
	let busy = $state<string | null>(null);

	// invite form
	let inviting = $state(false);
	let iEmail = $state('');
	let iName = $state('');
	let iRole = $state<Role>('admin');

	async function refresh() {
		try {
			const r = await load<{ items: U[]; me: string }>('/admins', data.demo);
			rows = r.items;
			me = r.me ?? data.me?.id ?? null;
		} catch (e) {
			err = (e as Error).message;
		} finally {
			loaded = true;
		}
	}
	$effect(() => {
		refresh();
	});

	const supers = $derived(rows.filter((r) => r.role === 'superadmin' && r.status === 'active').length);
	const isLastSuper = (u: U) => u.role === 'superadmin' && u.status === 'active' && supers <= 1;

	async function run(u: U | null, f: () => Promise<unknown>, ok: string) {
		busy = u?.id ?? 'invite';
		err = msg = null;
		try {
			await f();
			msg = ok;
			await refresh();
		} catch (e) {
			err = (e as Error).message;
		} finally {
			busy = null;
		}
	}

	function invite(e: SubmitEvent) {
		e.preventDefault();
		run(null, () => adm.post('/admins', { email: iEmail, name: iName || undefined, role: iRole }), `Invite sent to ${iEmail}. The link works once and expires in 48 hours.`).then(() => {
			if (!err) {
				iEmail = iName = '';
				iRole = 'admin';
				inviting = false;
			}
		});
	}
	const setRole = (u: U, role: Role) => run(u, () => adm.put(`/admins/${u.id}`, { role }), `${u.email} is now ${ROLE_LABEL[role]}. Their sessions were signed out.`);
	function deactivate(u: U) {
		if (!confirm(`Deactivate ${u.email}? They're signed out everywhere and can't sign in until reactivated.`)) return;
		run(u, () => adm.post(`/admins/${u.id}/deactivate`), `${u.email} deactivated`);
	}
	const reactivate = (u: U) => run(u, () => adm.post(`/admins/${u.id}/reactivate`), `${u.email} reactivated`);
	function reset2fa(u: U) {
		if (!confirm(`Reset two-factor for ${u.email}? Their authenticator stops working and they'll set up a new one at next sign-in.`)) return;
		run(u, () => adm.post(`/admins/${u.id}/reset-2fa`), `2FA reset for ${u.email}`);
	}
	let openSess = $state<string | null>(null);
	let sess = $state<Sess[]>([]);
	async function toggleSessions(u: U) {
		if (openSess === u.id) return (openSess = null);
		openSess = u.id;
		sess = [];
		sess = (await adm.get<{ items: Sess[] }>(`/admins/${u.id}/sessions`).catch(() => ({ items: [] }))).items;
	}
	function signOut(u: U) {
		if (!confirm(`Sign ${u.email} out of every device?`)) return;
		run(u, () => adm.post(`/admins/${u.id}/sign-out`), `${u.email} signed out everywhere`).then(() => (openSess = null));
	}
	const resend = (u: U) => run(u, () => adm.post(`/admins/${u.id}/resend-invite`), `New invite sent to ${u.email}`);

	const rtf = new Intl.RelativeTimeFormat('en-AU', { numeric: 'auto', style: 'short' });
	function rel(iso: string | null) {
		if (!iso) return '—';
		const s = (new Date(iso).getTime() - Date.now()) / 1000;
		const a = Math.abs(s);
		if (a < 60) return 'just now';
		if (a < 3600) return rtf.format(Math.round(s / 60), 'minute');
		if (a < 86400) return rtf.format(Math.round(s / 3600), 'hour');
		return rtf.format(Math.round(s / 86400), 'day');
	}
	const abs = (iso: string | null) => (iso ? new Date(iso).toLocaleString('en-AU', { timeZone: 'Australia/Sydney', dateStyle: 'medium', timeStyle: 'short' }) : '');
	const initial = (u: U) => (u.name || u.email).slice(0, 1).toUpperCase();
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">System</p><h1>Users</h1></div>
		<div class="actions"><button class="btn a-btn" onclick={() => (inviting = !inviting)} aria-expanded={inviting}><Icon name="plus" size={14} />&nbsp;Invite Admin</button></div>
	</header>

	<div class="roles">
		<div><p class="label">Superadmin<Info term="role_superadmin" /></p><p class="rd">Everything, including finance, data, audit, settings and users.</p></div>
		<div><p class="label">Admin<Info term="role_admin" /></p><p class="rd">Catalogue, content, sales, orders, inventory, customers and partners.</p></div>
		<div><p class="label">Two-Factor<Info term="totp" /></p><p class="rd">Required for every account. New admins set it up right after accepting.</p></div>
	</div>

	{#if inviting}
		<form class="a-card invite" onsubmit={invite}>
			<h2>Invite Admin<Info term="invite" /></h2>
			<div class="inv-row">
				<label class="field"><span>Email</span><input type="email" required autocomplete="off" bind:value={iEmail} /></label>
				<label class="field"><span>Name</span><input autocomplete="off" maxlength="80" bind:value={iName} /></label>
				<label class="field"><span>Role</span>
					<select bind:value={iRole}><option value="admin">Admin</option><option value="superadmin">Superadmin</option></select>
				</label>
				<div class="inv-go">
					<button class="btn a-btn" disabled={busy === 'invite'}>{busy === 'invite' ? 'Sending…' : 'Send Invite'}</button>
					<button type="button" class="btn ghost a-btn" onclick={() => (inviting = false)}>Cancel</button>
				</div>
			</div>
		</form>
	{/if}

	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if msg}<p class="notice ok" role="status">{msg}</p>{/if}

	<div class="scroll">
		<table class="a-table">
			<thead>
				<tr><th>User</th><th>Role</th><th>Status</th><th>2FA<Info term="reset_2fa" /></th><th>Last Login</th><th>Last Active<Info term="last_active" /></th><th class="r">Actions</th></tr>
			</thead>
			<tbody>
				{#if !loaded}
					<tr><td colspan="7" class="label">Loading…</td></tr>
				{/if}
				{#each rows as u (u.id)}
					{@const self = u.id === me}
					<tr class:off={u.status === 'deactivated'}>
						<td>
							<div class="who">
								<span class="av" class:sup={u.role === 'superadmin'} aria-hidden="true">{initial(u)}</span>
								<div>
									<p class="nm">{u.name || u.email.split('@')[0]}{#if self}<span class="you">You</span>{/if}</p>
									<p class="em">{u.email}</p>
								</div>
							</div>
						</td>
						<td>
							{#if self || u.status === 'deactivated'}
								<span class="pill" class:on={u.role === 'superadmin'}>{ROLE_LABEL[u.role]}</span>
							{:else}
								<select
									class="role-sel"
									value={u.role}
									disabled={busy === u.id || isLastSuper(u)}
									title={isLastSuper(u) ? 'The last active superadmin can’t be demoted' : ''}
									aria-label="Role for {u.email}"
									onchange={(e) => setRole(u, e.currentTarget.value as Role)}
								>
									<option value="superadmin">Superadmin</option>
									<option value="admin">Admin</option>
								</select>
							{/if}
						</td>
						<td>
							<span class="pill" class:on={u.status === 'active'} class:draft={u.status === 'invited'} class:off={u.status === 'deactivated'}>{u.status === 'invited' ? 'Invited' : u.status === 'active' ? 'Active' : 'Deactivated'}</span>
							{#if u.status === 'invited' && u.invite_expires_at}<p class="hint">{new Date(u.invite_expires_at) > new Date() ? `Link expires ${rel(u.invite_expires_at)}` : 'Link expired'}</p>{/if}
						</td>
						<td>{#if u.totp_enabled}<span class="tf on"><Icon name="shield" size={14} /> On</span>{:else}<span class="tf"><Icon name="shield" size={14} /> {u.status === 'invited' ? 'Pending' : 'Not Set Up'}</span>{/if}</td>
						<td class="mono" data-l="Login" title={abs(u.last_login_at)}>{rel(u.last_login_at)}</td>
						<td class="mono" data-l="Active" title={abs(u.last_active_at)}>{rel(u.last_active_at)}</td>
						<td class="r">
							<div class="acts">
								{#if u.status === 'active'}<button class="mini" onclick={() => toggleSessions(u)} aria-expanded={openSess === u.id}>Sessions · {u.sessions}</button>{/if}
								{#if !self && u.status === 'active' && u.sessions}<button class="mini" disabled={busy === u.id} onclick={() => signOut(u)}>Sign Out</button>{/if}
								{#if u.status === 'invited'}<button class="mini" disabled={busy === u.id} onclick={() => resend(u)}>Resend Invite</button>{/if}
								{#if !self && u.status === 'active' && u.totp_enabled}<button class="mini" disabled={busy === u.id} onclick={() => reset2fa(u)}>Reset 2FA</button>{/if}
								{#if !self && u.status !== 'deactivated'}
									<button class="mini danger" disabled={busy === u.id || isLastSuper(u)} title={isLastSuper(u) ? 'The last active superadmin can’t be deactivated' : ''} onclick={() => deactivate(u)}>Deactivate</button>
								{:else if u.status === 'deactivated'}
									<button class="mini" disabled={busy === u.id} onclick={() => reactivate(u)}>Reactivate</button>
								{/if}
							</div>
						</td>
					</tr>
					{#if openSess === u.id}
						<tr class="sess"><td colspan="7"><SessionList items={sess} /></td></tr>
					{/if}
				{/each}
			</tbody>
		</table>
	</div>
	<p class="foot">Role changes, deactivation and 2FA resets sign the person out everywhere. Every change is recorded in the Audit Log.</p>
</div>

<style>
	.roles {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 1px;
		background: var(--grey-3);
		border: 1px solid var(--grey-3);
		margin-bottom: 20px;
	}
	.roles > div {
		background: var(--white);
		padding: 14px 16px;
	}
	.roles p {
		margin: 0;
	}
	.rd {
		margin-top: 6px !important;
		font-size: 13px;
		color: var(--grey-2);
	}
	.invite {
		margin-bottom: 20px;
	}
	.inv-row {
		display: grid;
		grid-template-columns: 2fr 1.4fr 1fr auto;
		gap: 12px;
		align-items: end;
	}
	.inv-row input,
	.inv-row select {
		height: 40px;
		font-size: 14px;
	}
	.inv-go {
		display: flex;
		gap: 8px;
	}
	.inv-go .a-btn {
		height: 40px;
	}
	.scroll {
		overflow-x: auto;
	}
	.who {
		display: flex;
		align-items: center;
		gap: 12px;
	}
	.who p {
		margin: 0;
	}
	.av {
		flex: none;
		display: grid;
		place-items: center;
		width: 32px;
		height: 32px;
		background: var(--grey-1);
		font-weight: 600;
		font-size: 13px;
	}
	.av.sup {
		background: var(--ink);
		color: var(--white);
	}
	.nm {
		font-weight: 500;
		font-size: 14px;
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.em {
		font-size: 12px;
		color: var(--grey-2);
	}
	.you {
		font-size: 9px;
		font-weight: 600;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		padding: 2px 6px;
		background: var(--accent);
		color: var(--white);
	}
	.role-sel {
		height: 32px;
		padding: 0 8px;
		border: 1px solid var(--grey-3);
		background: var(--white);
		font-family: var(--font-body);
		font-size: 12px;
	}
	.role-sel:disabled {
		color: var(--grey-2);
		cursor: not-allowed;
	}
	.hint {
		margin: 4px 0 0;
		font-size: 11px;
		color: var(--grey-2);
	}
	.tf {
		white-space: nowrap;
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: 12px;
		color: var(--danger);
	}
	.tf.on {
		color: var(--ok);
	}
	.acts {
		display: flex;
		gap: 4px;
		justify-content: flex-end;
		flex-wrap: nowrap;
	}
	.mini {
		height: 28px;
		padding: 0 10px;
		border: 1px solid var(--grey-3);
		background: var(--white);
		color: var(--ink);
		font-family: var(--font-body);
		font-size: 11px;
		font-weight: 500;
		white-space: nowrap;
		cursor: pointer;
		transition:
			border-color var(--dur-fast) var(--ease),
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	.mini:hover:not(:disabled) {
		border-color: var(--ink);
	}
	.mini:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}
	.mini[aria-expanded='true'] {
		background: var(--ink);
		color: var(--white);
		border-color: var(--ink);
	}
	.mini.danger:not(:disabled):hover,
	.danger:not(:disabled):hover {
		background: var(--danger);
		border-color: var(--danger);
		color: var(--white);
	}
	tr.off td {
		color: var(--grey-2);
	}
	tr.sess > td {
		background: var(--grey-1);
		padding: 12px 16px !important;
	}
	.foot {
		margin-top: 16px;
		font-size: 12px;
		color: var(--grey-2);
	}
	@media (max-width: 900px) {
		.roles,
		.inv-row {
			grid-template-columns: 1fr;
		}
	}
	/* Phones: each user becomes a card (no sideways scrolling). */
	@media (max-width: 720px) {
		.a-table thead {
			display: none;
		}
		.a-table,
		.a-table tbody,
		.a-table tr,
		.a-table td {
			display: block;
		}
		.a-table tr {
			display: grid;
			grid-template-columns: 1fr auto;
			gap: 8px 12px;
			padding: 14px 0;
			border-bottom: 1px solid var(--grey-3);
		}
		.a-table td {
			border: 0;
			padding: 0;
		}
		.a-table td:first-child {
			grid-column: 1 / -1;
		}
		.a-table td.mono::before {
			content: attr(data-l) ' ';
			color: var(--grey-2);
		}
		.a-table td.r {
			grid-column: 1 / -1;
		}
		.acts {
			justify-content: flex-start;
			flex-wrap: wrap;
		}
		.em {
			word-break: break-all;
		}
	}
</style>
