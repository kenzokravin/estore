<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import Icon from '$lib/admin/Icon.svelte';
	import { adm } from '$lib/admin/api';
	import { aud, num, dt, date } from '$lib/admin/fmt';

	type Key = { id: string; prefix: string; created_at: string; retires_at: string | null; active: boolean };
	type Platform = {
		id: string;
		name: string;
		status: 'active' | 'revoked';
		rate_limit_per_min: number;
		expires_at: string | null;
		created_at: string;
		rotated_at: string | null;
		revoked_at: string | null;
		last_used_at: string | null;
		keys: Key[];
		orders_30d: number;
		revenue_30d_aud: number;
		sessions_30d: number;
	};
	type List = { items: Platform[]; endpoint: string; signing: { algorithm: string; max_skew_seconds: number; idempotency_hours: number } };
	type Issued = { platform: Platform; api_key: string; signing_secret: string; old_keys_retire_at?: string };

	let list = $state<List | null>(null);
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let busy = $state(false);

	// Create
	let creating = $state(false);
	let name = $state('');
	let rate = $state('120');
	let expires = $state('');
	// Shown-once secrets
	let issued = $state<(Issued & { kind: 'created' | 'rotated' }) | null>(null);
	let stored = $state(false);
	let copied = $state<string | null>(null);
	// Rotate / revoke / edit
	let rotating = $state<Platform | null>(null);
	let overlap = $state('24');
	let revoking = $state<Platform | null>(null);
	let typed = $state('');
	let editing = $state<string | null>(null);
	let editRate = $state('');
	let editExpires = $state('');

	async function refresh() {
		try {
			list = await adm.get<List>('/agents/platforms');
		} catch (e) {
			err = (e as Error).message;
		}
	}
	$effect(() => {
		refresh();
	});

	const isoFromDate = (d: string) => (d ? new Date(`${d}T23:59:59+10:00`).toISOString() : null);
	const dateOnly = (iso: string | null) => (iso ? new Date(iso).toLocaleDateString('en-CA', { timeZone: 'Australia/Sydney' }) : '');
	const soon = (iso: string | null) => !!iso && new Date(iso).getTime() - Date.now() < 14 * 86400e3;
	const stale = (p: Platform) => Date.now() - new Date(p.last_used_at ?? p.created_at).getTime() > 30 * 86400e3;

	async function run<T>(f: () => Promise<T>): Promise<T | undefined> {
		busy = true;
		err = msg = null;
		try {
			return await f();
		} catch (e) {
			err = (e as Error).message;
		} finally {
			busy = false;
		}
	}

	async function create(e: SubmitEvent) {
		e.preventDefault();
		const r = await run(() =>
			adm.post<Issued>('/agents/platforms', { name: name.trim(), rate_limit_per_min: Number(rate) || 120, expires_at: isoFromDate(expires) })
		);
		if (r) {
			issued = { ...r, kind: 'created' };
			stored = false;
			creating = false;
			name = '';
			rate = '120';
			expires = '';
			await refresh();
		}
	}

	async function rotate() {
		if (!rotating) return;
		const p = rotating;
		const r = await run(() => adm.post<Issued>(`/agents/platforms/${p.id}/rotate`, { overlap_hours: Number(overlap) }));
		if (r) {
			issued = { ...r, kind: 'rotated' };
			stored = false;
			rotating = null;
			await refresh();
		}
	}

	async function revoke() {
		if (!revoking || typed.trim() !== 'REVOKE') return;
		const p = revoking;
		const r = await run(() => adm.post<Platform>(`/agents/platforms/${p.id}/revoke`, {}));
		if (r) {
			msg = `${p.name} revoked — its keys stopped working immediately.`;
			revoking = null;
			await refresh();
		}
	}

	function startEdit(p: Platform) {
		editing = p.id;
		editRate = String(p.rate_limit_per_min);
		editExpires = dateOnly(p.expires_at);
	}
	async function saveEdit(p: Platform) {
		const r = await run(() =>
			adm.put<Platform>(`/agents/platforms/${p.id}`, { rate_limit_per_min: Number(editRate), expires_at: isoFromDate(editExpires) })
		);
		if (r) {
			editing = null;
			msg = `${p.name} updated.`;
			await refresh();
		}
	}

	async function copy(label: string, value: string) {
		try {
			await navigator.clipboard.writeText(value);
			copied = label;
			setTimeout(() => copied === label && (copied = null), 1600);
		} catch {
			err = 'Copy failed — select the text and copy it manually.';
		}
	}

	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			rotating = null;
			revoking = null;
		}
	}
</script>

<svelte:window onkeydown={onKey} />

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Agents</p><h1>Platforms<Info term="agent_platform" /></h1></div>
		<div class="actions">
			<button class="btn a-btn" onclick={() => (creating = !creating)} aria-expanded={creating}><Icon name="plus" size={14} />&nbsp;New Platform</button>
		</div>
	</header>

	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if msg}<p class="notice ok" role="status">{msg}</p>{/if}

	{#if issued}
		<section class="a-card once" aria-labelledby="once-h">
			<div class="once-head">
				<h2 id="once-h">{issued.kind === 'created' ? 'New Credentials' : 'Rotated Credentials'} · {issued.platform.name}</h2>
				<span class="pill live">Shown Once</span>
			</div>
			<p class="t">
				Send these to the platform over a secure channel. We only keep a fingerprint of the key and an encrypted copy of the secret, so they can't be shown again.
				{#if issued.old_keys_retire_at}The previous key keeps working until <strong>{dt(issued.old_keys_retire_at)}</strong>.{/if}
			</p>
			<div class="secret">
				<span class="label">API Key<Info term="api_key" /></span>
				<code class="val">{issued.api_key}</code>
				<button type="button" class="btn ghost a-btn" onclick={() => copy('key', issued!.api_key)}><Icon name={copied === 'key' ? 'check' : 'doc'} size={14} />&nbsp;{copied === 'key' ? 'Copied' : 'Copy'}</button>
			</div>
			<div class="secret">
				<span class="label">Signing Secret<Info term="signing_secret" /></span>
				<code class="val">{issued.signing_secret}</code>
				<button type="button" class="btn ghost a-btn" onclick={() => copy('secret', issued!.signing_secret)}><Icon name={copied === 'secret' ? 'check' : 'doc'} size={14} />&nbsp;{copied === 'secret' ? 'Copied' : 'Copy'}</button>
			</div>
			<div class="once-foot">
				<label class="check"><input type="checkbox" bind:checked={stored} /> I've Stored Both Securely</label>
				<button type="button" class="btn a-btn" disabled={!stored} onclick={() => (issued = null)}>Done</button>
			</div>
		</section>
	{/if}

	{#if creating}
		<form class="a-card" onsubmit={create}>
			<h2>New Platform</h2>
			<div class="a-row">
				<label class="field"><span>Name</span><input required maxlength="60" bind:value={name} placeholder="e.g. OpenAI ChatGPT" /></label>
				<label class="field"><span>Rate Limit / Min<Info term="rate_limit" /></span><input inputmode="numeric" bind:value={rate} /></label>
				<label class="field"><span>Expires (Optional)</span><input type="date" bind:value={expires} /></label>
			</div>
			<p class="hint">Creating a platform needs a fresh authenticator code if you haven't entered one in 12 hours.</p>
			<div class="actions">
				<button class="btn a-btn" disabled={busy || !name.trim()}>{busy ? 'Creating…' : 'Create & Show Key'}</button>
				<button type="button" class="btn ghost a-btn" onclick={() => (creating = false)}>Cancel</button>
			</div>
		</form>
	{/if}

	{#if list}
		<div class="scroll">
			<table class="a-table plat">
				<thead>
					<tr>
						<th>Platform</th><th>Status</th><th>Keys<Info term="key_rotation" /></th><th class="r">Rate / Min</th><th>Last Used</th><th>Expires</th>
						<th class="r">30-Day Orders</th><th class="r">30-Day Revenue</th><th></th>
					</tr>
				</thead>
				<tbody>
					{#each list.items as p (p.id)}
						<tr class:off={p.status !== 'active'}>
							<td><strong>{p.name}</strong><span class="sub">Created {date(p.created_at)}{p.rotated_at ? ` · rotated ${date(p.rotated_at)}` : ''}</span></td>
							<td><span class="pill" class:on={p.status === 'active'} class:off={p.status !== 'active'}>{p.status === 'active' ? 'Active' : 'Revoked'}</span></td>
							<td>
								<ul class="keys">
									{#each p.keys as k (k.id)}
										<li class:gone={!k.active}>
											<span class="mono">{k.prefix}…</span>
											{#if !k.retires_at}<span class="tag">Current</span>
											{:else if k.active}<span class="tag warn">Retires {dt(k.retires_at)}</span>
											{:else}<span class="tag">Retired</span>{/if}
										</li>
									{/each}
								</ul>
							</td>
							{#if editing === p.id}
								<td class="r"><input class="cell r" inputmode="numeric" bind:value={editRate} aria-label="Rate limit per minute" /></td>
								<td class="mono">{p.last_used_at ? dt(p.last_used_at) : 'Never'}</td>
								<td><input class="cell" type="date" bind:value={editExpires} aria-label="Expiry date" /></td>
							{:else}
								<td class="r mono">{num(p.rate_limit_per_min)}</td>
								<td class="mono" class:warnc={p.status === 'active' && stale(p)}>{p.last_used_at ? dt(p.last_used_at) : 'Never'}</td>
								<td class="mono" class:warnc={p.status === 'active' && soon(p.expires_at)}>{p.expires_at ? date(p.expires_at) : 'No Expiry'}</td>
							{/if}
							<td class="r mono">{num(p.orders_30d)} <span class="sub">{num(p.sessions_30d)} session{p.sessions_30d === 1 ? '' : 's'}</span></td>
							<td class="r mono">{aud(p.revenue_30d_aud)}</td>
							<td class="r act">
								{#if p.status === 'active'}
									{#if editing === p.id}
										<button class="btn a-btn" disabled={busy} onclick={() => saveEdit(p)}>Save</button>
										<button class="btn ghost a-btn" onclick={() => (editing = null)}>Cancel</button>
									{:else}
										<button class="btn ghost a-btn" onclick={() => startEdit(p)}>Edit</button>
										<button class="btn ghost a-btn" onclick={() => ((rotating = p), (overlap = '24'))}>Rotate</button>
										<button class="btn ghost a-btn danger" onclick={() => ((revoking = p), (typed = ''))}>Revoke</button>
									{/if}
								{:else}
									<span class="sub">Revoked {date(p.revoked_at)}</span>
								{/if}
							</td>
						</tr>
					{:else}
						<tr><td colspan="9" class="a-empty">No agent platforms yet. Tier 0 and Tier 1 need no key; create one when a platform (e.g. ChatGPT Instant Checkout) asks for Delegated Payment access.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>

		<section class="a-card how">
			<h2>How Platforms Connect<Info term="tier2" /></h2>
			<dl>
				<dt>Endpoint</dt><dd class="mono">{list.endpoint}</dd>
				<dt>Auth</dt><dd>Authorization: Bearer &lt;API key&gt;</dd>
				<dt>Signature<Info term="signing_secret" /></dt><dd>Signature: {list.signing.algorithm}, with a Timestamp header (± {list.signing.max_skew_seconds / 60} minutes)</dd>
				<dt>Retries<Info term="idempotency" /></dt><dd>Idempotency-Key on every POST; identical retries get the original response for {list.signing.idempotency_hours} hours</dd>
				<dt>Payment</dt><dd>Stripe Shared Payment Token — single-use and capped to the order total. Saved cards are never available to agents.</dd>
			</dl>
		</section>
	{/if}
</div>

{#if rotating}
	<div class="a-modal-scrim" role="presentation" onclick={() => (rotating = null)}></div>
	<div class="a-modal" role="dialog" aria-modal="true" aria-labelledby="rot-h">
		<h2 id="rot-h">Rotate {rotating.name}</h2>
		<p>Issues a new API key and signing secret. The current pair keeps working for the overlap, so the platform can switch without failed requests.</p>
		<label class="field"><span>Overlap</span>
			<select bind:value={overlap}>
				<option value="0">None — Stop The Old Key Now</option>
				<option value="1">1 Hour</option>
				<option value="24">24 Hours</option>
				<option value="72">3 Days</option>
				<option value="168">7 Days</option>
			</select>
		</label>
		<div class="actions">
			<button class="btn a-btn" disabled={busy} onclick={rotate}>{busy ? 'Rotating…' : 'Rotate & Show New Key'}</button>
			<button class="btn ghost a-btn" onclick={() => (rotating = null)}>Cancel</button>
		</div>
	</div>
{/if}

{#if revoking}
	<div class="a-modal-scrim" role="presentation" onclick={() => (revoking = null)}></div>
	<div class="a-modal" role="dialog" aria-modal="true" aria-labelledby="rev-h">
		<h2 id="rev-h">Revoke {revoking.name}</h2>
		<p>Every key for this platform stops working on its next request. Orders already placed are unaffected. This can't be undone — you'd create a new platform instead.</p>
		<label class="field"><span>Type REVOKE To Confirm</span><input bind:value={typed} autocomplete="off" /></label>
		<div class="actions">
			<button class="btn a-btn danger-solid" disabled={busy || typed.trim() !== 'REVOKE'} onclick={revoke}>{busy ? 'Revoking…' : 'Revoke Now'}</button>
			<button class="btn ghost a-btn" onclick={() => (revoking = null)}>Cancel</button>
		</div>
	</div>
{/if}

<style>
	.scroll {
		overflow-x: auto;
		margin-bottom: 20px;
	}
	.plat td {
		vertical-align: top;
	}
	.plat td.mono {
		white-space: nowrap;
	}
	.sub {
		display: block;
		font-size: 11px;
		color: var(--grey-2);
		font-variant-numeric: tabular-nums;
		margin-top: 2px;
	}
	tr.off td {
		color: var(--grey-2);
	}
	.keys {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 4px;
	}
	.keys li {
		display: flex;
		gap: 8px;
		align-items: center;
		flex-wrap: wrap;
	}
	.keys li.gone {
		color: var(--grey-2);
		text-decoration: line-through;
	}
	.tag {
		font-size: 10px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--grey-2);
	}
	.tag.warn,
	.warnc {
		color: var(--accent);
	}
	.act {
		white-space: nowrap;
	}
	.act .btn + .btn {
		margin-left: 6px;
	}
	.danger {
		color: var(--danger);
	}
	.danger-solid {
		background: var(--danger);
		border-color: var(--danger);
	}
	.once {
		border: 2px solid var(--ink);
		margin-bottom: 20px;
	}
	.once-head {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
	}
	.once-head h2 {
		font-size: 14px;
		font-family: var(--font-body);
		font-weight: 400;
		letter-spacing: 0.08em;
		color: var(--grey-2);
		margin: 0;
	}
	.t {
		margin: 0;
		font-size: 14px;
	}
	.secret {
		display: grid;
		grid-template-columns: 150px minmax(0, 1fr) auto;
		gap: 12px;
		align-items: center;
		padding: 10px 0;
		border-top: 1px solid var(--grey-3);
	}
	.val {
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 13px;
		background: var(--grey-1);
		padding: 8px 10px;
		overflow-wrap: anywhere;
		user-select: all;
	}
	.once-foot {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
	}
	.hint {
		margin: 0;
		font-size: 12px;
		color: var(--grey-2);
	}
	.how dl {
		display: grid;
		grid-template-columns: 140px minmax(0, 1fr);
		gap: 8px 16px;
		margin: 0;
		font-size: 13px;
	}
	.how dt {
		font-size: 10px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--grey-2);
		padding-top: 2px;
	}
	.how dd {
		margin: 0;
		overflow-wrap: anywhere;
	}
	.cell.r {
		text-align: right;
		max-width: 90px;
	}
	@media (max-width: 720px) {
		.secret {
			grid-template-columns: minmax(0, 1fr);
		}
		.how dl {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
