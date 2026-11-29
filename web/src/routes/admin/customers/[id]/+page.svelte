<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { SEGMENT_TERM } from '$lib/admin/glossary';
	import { page } from '$app/state';
	import { load } from '$lib/admin/mock';
	import { aud, date, dt } from '$lib/admin/fmt';
	import { adm } from '$lib/admin/api';
	import { isSuper } from '$lib/admin/roles';
	import SessionList, { type Sess } from '$lib/admin/SessionList.svelte';
	import SavedMethods from '$lib/admin/SavedMethods.svelte';

	let { data } = $props();

	type C = {
		id: string;
		email: string;
		name: string | null;
		created_at: string;
		orders: { number: string; placed_at: string; status: string; total_aud: number }[];
		ltv_aud: number;
		aov_aud: number;
		first_channel: string | null;
		last_channel: string | null;
		rfm: { r: number; f: number; m: number; segment: string };
		newsletter: { status: string; since: string } | null;
		logins: { at: string; ip: string; ua: string; success: boolean }[];
		refunds: { order_number: string; amount_aud: number; status: string; at: string }[];
		org: { id: string; name: string } | null;
	};
	let c = $state<C | null>(null);
	let err = $state<string | null>(null);
	$effect(() => {
		load<C>(`/customers/${page.params.id}`, data.demo)
			.then((x) => (c = x))
			.catch((e) => (err = e.message));
	});
	// S22: superadmins see and end this customer's sessions.
	const sup = $derived(isSuper(data.me?.role));
	let sess = $state<Sess[] | null>(null);
	let sMsg = $state<string | null>(null);
	async function loadSessions() {
		sess = (await adm.get<{ items: Sess[] }>(`/customers/${page.params.id}/sessions`).catch(() => ({ items: [] }))).items;
	}
	$effect(() => {
		if (sup && !data.demo) loadSessions();
	});
	async function signOut() {
		if (!c || !confirm(`Sign ${c.email} out of every device?`)) return;
		try {
			const r = await adm.post<{ sessions: number }>(`/customers/${page.params.id}/sign-out`);
			sMsg = `Signed out ${r.sessions} session${r.sessions === 1 ? '' : 's'}.`;
			await loadSessions();
		} catch (e) {
			err = (e as Error).message;
		}
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label"><a href="/admin/customers">Customers</a> / {c?.email ?? ''}</p><h1>{c?.name ?? c?.email ?? 'Customer'}</h1></div>
		{#if c}<div class="actions"><span class="pill on">{c.rfm.segment}</span>{#if SEGMENT_TERM[c.rfm.segment]}<Info term={SEGMENT_TERM[c.rfm.segment]} />{/if}</div>{/if}
	</header>
	{#if err}<p class="notice err">{err}</p>{/if}
	{#if c}
		<div class="kpis">
			<div><p class="label">Lifetime Value<Info term="customer_ltv" /></p><p class="k">{aud(c.ltv_aud)}</p></div>
			<div><p class="label">Orders</p><p class="k">{c.orders.length}</p></div>
			<div><p class="label">AOV<Info term="aov" /></p><p class="k">{aud(c.aov_aud)}</p></div>
			<div><p class="label">RFM<Info term="rfm" /></p><p class="k mono">{c.rfm.r}·{c.rfm.f}·{c.rfm.m}</p><p class="d">recency · frequency · monetary (1–5)</p></div>
			<div><p class="label">Channel<Info term="first_touch" /></p><p class="k sm">{c.first_channel ?? '—'}</p><p class="d">latest<Info term="last_touch" />: {c.last_channel ?? '—'}</p></div>
		</div>
		<div class="a-grid">
			<div class="a-stack">
				<section class="a-card">
					<h2>Orders</h2>
					<div class="a-scroll">
						<table class="a-table">
							<thead><tr><th>Order</th><th>Date</th><th>Status</th><th class="r">Total</th></tr></thead>
							<tbody>
								{#each c.orders as o (o.number)}
									<tr><td class="mono"><a href="/admin/orders/{o.number}">#{o.number}</a></td><td class="mono">{date(o.placed_at)}</td><td><span class="pill {o.status}">{o.status}</span></td><td class="r mono">{aud(o.total_aud)}</td></tr>
								{/each}
							</tbody>
						</table>
					</div>
				</section>
				<section class="a-card">
					<h2>Refunds</h2>
					{#if c.refunds.length}
						<div class="a-scroll">
							<table class="a-table">
								<tbody>{#each c.refunds as r, i (i)}<tr><td class="mono">#{r.order_number}</td><td class="mono">{date(r.at)}</td><td><span class="pill">{r.status}</span></td><td class="r mono">{aud(r.amount_aud)}</td></tr>{/each}</tbody>
							</table>
						</div>
					{:else}<p class="muted">None.</p>{/if}
				</section>
			</div>
			<div class="a-stack">
				<section class="a-card">
					<h2>Profile</h2>
					<p class="mono">{c.email}</p>
					<p class="label">Customer since {date(c.created_at)}</p>
					{#if c.org}<p>Operator: <a href="/admin/operators/{c.org.id}">{c.org.name}</a></p>{/if}
				</section>
				<section class="a-card">
					<h2>Newsletter</h2>
					{#if c.newsletter}<p><span class="pill {c.newsletter.status}">{c.newsletter.status}</span> since {date(c.newsletter.since)}</p>{:else}<p class="muted">Not subscribed.</p>{/if}
				</section>
				{#if !data.demo}<SavedMethods customer={c.id} />{/if}
				{#if sup && sess}
					<section class="a-card">
						<h2>Sessions</h2>
						<SessionList items={sess} />
						{#if sMsg}<p class="notice ok" role="status">{sMsg}</p>{/if}
						{#if sess.length}<div><button class="btn ghost a-btn" onclick={signOut}>Sign Out Everywhere</button></div>{/if}
					</section>
				{/if}
				<section class="a-card">
					<h2>Login History</h2>
					<ul class="logins">
						{#each c.logins as l, i (i)}
							<li class:fail={!l.success}><span class="mono">{dt(l.at)}</span><span class="label">{l.ip} · {l.ua}</span>{#if !l.success}<span class="flag loss">Failed</span>{/if}</li>
						{/each}
					</ul>
				</section>
			</div>
		</div>
	{/if}
</div>

<style>
	.k.sm {
		font-size: 18px !important;
	}
	p {
		margin: 0;
	}
	.muted {
		color: var(--grey-2);
		font-size: 13px;
	}
	.logins {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 8px;
	}
	.logins li {
		display: grid;
		gap: 2px;
		font-size: 12px;
		padding-bottom: 8px;
		border-bottom: 1px solid var(--grey-3);
	}
</style>
