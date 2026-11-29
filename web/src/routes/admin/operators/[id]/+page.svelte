<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { adm } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { aud, cents, dollars } from '$lib/admin/fmt';
	import History from '$lib/admin/History.svelte';
	import SavedMethods from '$lib/admin/SavedMethods.svelte';

	let { data } = $props();

	type Org = {
		id: string;
		name: string;
		abn: string;
		status: 'pending' | 'approved' | 'rejected';
		type: string;
		contact_email: string;
		phone: string;
		website: string;
		terms: 'card' | 'net14' | 'net30';
		discount_pct: number;
		moq: number;
		members: { id: string; email: string; name: string; role: 'org_admin' | 'buyer' }[];
		prices: { variant_id: string; sku: string; label: string; base_aud: number; contract_aud: number | null }[];
	};
	const id = $derived(page.params.id ?? '');
	let o = $state<Org | null>(null);
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let newEmail = $state('');
	let newRole = $state<'org_admin' | 'buyer'>('buyer');

	$effect(() => {
		const cur = id;
		untrack(() =>
			load<Org>(`/orgs/${cur}`, data.demo)
				.then((r) => (o = r))
				.catch((e) => (err = e.message))
		);
	});

	async function run(fn: () => Promise<unknown>, ok: string) {
		err = null;
		try {
			await fn();
			msg = ok;
		} catch (x) {
			err = (x as Error).message;
		}
	}
	const save = () => run(() => adm.put(`/orgs/${id}`, o), 'Saved');
	const setStatus = (s: Org['status']) => run(async () => (await adm.put(`/orgs/${id}`, { status: s }), (o!.status = s)), s === 'approved' ? 'Approved — members can now sign in and bulk order' : `Marked ${s}`);
	const addMember = () =>
		run(async () => {
			const m = await adm.post<Org['members'][number]>(`/orgs/${id}/members`, { email: newEmail, role: newRole });
			o!.members.push(m);
			newEmail = '';
		}, 'Member invited');
	const removeMember = (mid: string) => confirm('Remove member?') && run(async () => (await adm.del(`/orgs/${id}/members/${mid}`), (o!.members = o!.members.filter((m) => m.id !== mid))), 'Member removed');
	const effective = (p: Org['prices'][number]) => Math.min(p.contract_aud ?? Infinity, Math.round((p.base_aud * (100 - (o?.discount_pct ?? 0))) / 100));
</script>

<div class="a-page wide">
	<header class="a-head">
		<div><p class="label"><a href="/admin/operators">Operators</a> / {o?.abn ?? ''}</p><h1>{o?.name ?? 'Operator'}</h1></div>
		{#if o}
			<div class="actions">
				<span class="pill" class:on={o.status === 'approved'} class:draft={o.status === 'pending'}>{o.status}</span>
				{#if o.status !== 'approved'}<button class="btn a-btn" onclick={() => setStatus('approved')}>Approve</button>{/if}
				{#if o.status === 'pending'}<button class="btn ghost a-btn" onclick={() => setStatus('rejected')}>Reject</button>{/if}
				<button class="btn a-btn" onclick={save}>Save</button>
			</div>
		{/if}
	</header>
	{#if err}<p class="notice err">{err}</p>{/if}
	{#if msg}<p class="notice ok">{msg}</p>{/if}
	{#if o}
		<div class="a-grid">
			<div class="a-stack">
				<section class="a-card">
					<h2>Contract Prices (AUD inc GST)<Info term="contract_price" /></h2>
					<p class="hint">Blank = org-wide % discount applies. Operators always pay the lowest of contract price, % discount, or a live sale.</p>
					<div class="a-scroll">
						<table class="a-table">
							<thead><tr><th>Variant</th><th class="r">Base</th><th class="r">Contract</th><th class="r">Effective</th></tr></thead>
							<tbody>
								{#each o.prices as p (p.variant_id)}
									<tr>
										<td>{p.label}<br /><span class="mono label">{p.sku}</span></td>
										<td class="r mono">{aud(p.base_aud)}</td>
										<td class="r"><input class="cell n" inputmode="decimal" placeholder="—" value={dollars(p.contract_aud)} onchange={(e) => (p.contract_aud = cents(e.currentTarget.value))} aria-label="Contract price {p.sku}" /></td>
										<td class="r mono">{aud(effective(p))}</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				</section>
				<section class="a-card">
					<h2>Members</h2>
					<div class="a-scroll">
						<table class="a-table">
							<tbody>
								{#each o.members as m (m.id)}
									<tr>
										<td>{m.name}<br /><span class="mono label">{m.email}</span></td>
										<td><select class="cell" bind:value={m.role}><option value="org_admin">Org Admin</option><option value="buyer">Buyer</option></select></td>
										<td class="r"><button class="btn ghost a-btn" onclick={() => removeMember(m.id)}>Remove</button></td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
					<form class="add" onsubmit={(e) => (e.preventDefault(), addMember())}>
						<input class="input" type="email" required placeholder="email@business.com" bind:value={newEmail} />
						<select class="input" bind:value={newRole}><option value="buyer">Buyer</option><option value="org_admin">Org Admin</option></select>
						<button class="btn a-btn">Invite</button>
					</form>
				</section>
			</div>
			<div class="a-stack">
				<section class="a-card">
					<h2>Terms</h2>
					<label class="field"><span>Payment Terms<Info term="net_terms" /></span><select bind:value={o.terms}><option value="card">Card Only</option><option value="net14">Net 14 (Invoice)</option><option value="net30">Net 30 (Invoice)</option></select></label>
					<div class="a-row">
						<label class="field"><span>Org-Wide Discount %<Info term="org_discount" /></span><input type="number" min="0" max="60" bind:value={o.discount_pct} /></label>
						<label class="field"><span>Min Order (Units)<Info term="moq" /></span><input type="number" min="0" bind:value={o.moq} /></label>
					</div>
				</section>
				<section class="a-card">
					<h2>Business</h2>
					<p class="mono">ABN {o.abn}</p>
					<p>{o.type}</p>
					<p class="mono">{o.contact_email}</p>
					<p class="mono">{o.phone}</p>
					{#if o.website}<a class="mono" href={o.website} target="_blank" rel="noopener">{o.website}</a>{/if}
				</section>
				{#if !data.demo}<SavedMethods org={id} />{/if}
				<History entityType="org" entityId={id} demo={data.demo} />
			</div>
		</div>
	{/if}
</div>

<style>
	.wide {
		max-width: 1440px;
	}
	.n {
		max-width: 100px;
		text-align: right;
	}
	.hint {
		font-size: 12px;
		color: var(--grey-2);
		margin: 0;
	}
	.add {
		display: flex;
		gap: 6px;
	}
	.add .input {
		height: 36px;
	}
	p {
		margin: 0;
	}
</style>
