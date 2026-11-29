<script lang="ts">
	import { page } from '$app/state';
	import Info from '$lib/admin/Info.svelte';
	import { adm } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { aud, num, date } from '$lib/admin/fmt';
	import SocialLinks, { SOCIAL_PLATFORMS, PLATFORM_LABEL, compactNum, type Socials } from '$lib/components/SocialLinks.svelte';
	import SocialsEditor from '$lib/components/SocialsEditor.svelte';

	let { data } = $props();

	type A = {
		id: string;
		name: string;
		email: string;
		code: string;
		status: 'pending' | 'approved' | 'rejected' | 'suspended';
		socials: Socials;
		application: { audience?: string; message?: string; platform?: string; handle?: string } | null;
		created_at: string;
		discount_pct: number;
		commission_pct: number;
		clicks: number;
		orders: number;
		revenue_aud: number;
		pending_aud: number;
		payable_aud: number;
		paid_aud: number;
	};
	type Com = { order_number: string; at: string; amount_aud: number; status: string };

	const id = $derived(page.params.id ?? '');
	let a = $state<A | null>(null);
	let coms = $state<Com[]>([]);
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let editing = $state(false);
	let draft = $state<Socials>({});
	let saving = $state(false);
	let allComs = $state(false);

	async function refresh() {
		try {
			a = await load<A>(`/affiliates/${id}`, data.demo);
			coms = (await load<{ items: Com[] }>(`/affiliates/${id}/commissions`, data.demo).catch(() => ({ items: [] }))).items;
		} catch (e) {
			err = (e as Error).message;
		}
	}
	$effect(() => {
		void id;
		refresh();
	});

	function edit() {
		draft = JSON.parse(JSON.stringify(a?.socials ?? {}));
		editing = true;
		msg = err = null;
	}
	async function save() {
		saving = true;
		err = msg = null;
		try {
			await adm.put(`/affiliates/${id}`, { socials: draft });
			editing = false;
			msg = 'Socials saved';
			await refresh();
		} catch (e) {
			err = (e as Error).message;
		} finally {
			saving = false;
		}
	}
	async function setStatus(status: A['status']) {
		err = msg = null;
		try {
			await adm.put(`/affiliates/${id}`, { status });
			msg = `Affiliate ${status}`;
			await refresh();
		} catch (e) {
			err = (e as Error).message;
		}
	}
	const links = $derived(a ? SOCIAL_PLATFORMS.filter((p) => a!.socials?.[p]) : []);
	const reach = $derived(a ? Object.values(a.socials?.followers ?? {}).reduce((s, n) => s + (n ?? 0), 0) : 0);
</script>

<div class="a-page">
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if msg}<p class="notice ok" role="status">{msg}</p>{/if}
	{#if a}
		<header class="a-head">
			<div>
				<p class="label"><a class="crumb" href="/admin/affiliates">Affiliates</a> / Since {date(a.created_at)}</p>
				<h1>{a.name}</h1>
				<p class="sub">{a.email} · Code <strong class="mono">{a.code}</strong></p>
			</div>
			<div class="actions">
				<span class="pill" class:on={a.status === 'approved'} class:draft={a.status === 'pending'}>{a.status}</span>
				{#if a.status === 'pending'}
					<button class="btn a-btn" onclick={() => setStatus('approved')}>Approve</button>
					<button class="btn ghost a-btn" onclick={() => setStatus('rejected')}>Reject</button>
				{:else if a.status === 'approved'}
					<button class="btn ghost a-btn" onclick={() => setStatus('suspended')}>Suspend</button>
				{:else}
					<button class="btn ghost a-btn" onclick={() => setStatus('approved')}>Approve</button>
				{/if}
			</div>
		</header>

		<div class="kpis">
			<div><p class="label">Clicks</p><p class="k">{num(a.clicks)}</p></div>
			<div><p class="label">Orders</p><p class="k">{num(a.orders)}</p></div>
			<div><p class="label">Revenue</p><p class="k">{aud(a.revenue_aud)}</p></div>
			<div><p class="label">Pending<Info term="commission_hold" /></p><p class="k">{aud(a.pending_aud)}</p></div>
			<div><p class="label">Payable</p><p class="k">{aud(a.payable_aud)}</p></div>
			<div><p class="label">Paid</p><p class="k">{aud(a.paid_aud)}</p></div>
		</div>

		<div class="a-grid">
			<div class="a-stack">
				<section class="a-card">
					<div class="card-h">
						<h2>Socials<Info term="socials" /></h2>
						{#if !editing}<button class="btn ghost a-btn" onclick={edit}>Edit</button>{/if}
					</div>
					{#if editing}
						<SocialsEditor bind:value={draft} />
						<div class="row-actions">
							<button class="btn a-btn" onclick={save} disabled={saving}>{saving ? 'Saving…' : 'Save Socials'}</button>
							<button class="btn ghost a-btn" onclick={() => (editing = false)}>Cancel</button>
						</div>
					{:else if links.length}
						<ul class="soc">
							{#each links as p (p)}
								<li>
									<SocialLinks socials={{ [p]: a.socials[p] }} />
									<span class="pl">{PLATFORM_LABEL[p]}</span>
									<a class="url" href={a.socials[p]} target="_blank" rel="noopener noreferrer nofollow">{a.socials[p]!.replace(/^https:\/\/(www\.)?/, '')}</a>
									<span class="fo">{p !== 'website' && a.socials.followers?.[p] ? `${compactNum(a.socials.followers[p]!)} followers` : ''}</span>
								</li>
							{/each}
						</ul>
						{#if reach}<p class="reach">Self-reported reach: <strong>{compactNum(reach)}</strong></p>{/if}
					{:else}
						<p class="a-empty" style="padding:12px 0">No socials on file.</p>
					{/if}
				</section>

				<section class="a-card">
					<h2>Commissions</h2>
					<div class="a-scroll">
						<table class="a-table">
							<thead><tr><th>Order</th><th>Date</th><th>Status</th><th class="r">Commission</th></tr></thead>
							<tbody>
								{#each allComs ? coms : coms.slice(0, 12) as c (c.order_number)}
									<tr><td class="mono">#{c.order_number}</td><td class="mono">{date(c.at)}</td><td><span class="pill" class:on={c.status === 'paid'} class:off={c.status === 'reversed'}>{c.status}</span></td><td class="r mono">{aud(c.amount_aud)}</td></tr>
								{:else}
									<tr><td colspan="4" class="label">No commissions yet.</td></tr>
								{/each}
							</tbody>
						</table>
					</div>
					{#if coms.length > 12 && !allComs}<div><button class="btn ghost a-btn" onclick={() => (allComs = true)}>Show All {coms.length}</button></div>{/if}
				</section>
			</div>
			<div class="a-stack">
				<section class="a-card">
					<h2>Terms</h2>
					<dl>
						<dt>Buyer Discount<Info term="buyer_discount" /></dt><dd class="mono">{a.discount_pct}%</dd>
						<dt>Commission<Info term="commission" /></dt><dd class="mono">{a.commission_pct}%</dd>
						<dt>Link</dt><dd class="mono">/?ref={a.code}</dd>
					</dl>
					<p class="hint">Change rates from the Affiliates list.</p>
				</section>
				<section class="a-card">
					<h2>Application</h2>
					{#if a.application?.audience}<p class="ap"><span class="label">Audience</span><br />{a.application.audience}</p>{/if}
					{#if a.application?.message}<p class="ap msg"><span class="label">Why Southstar</span><br />{a.application.message}</p>{/if}
					{#if !a.application?.audience && !a.application?.message}<p class="hint">No notes with the application.</p>{/if}
				</section>
			</div>
		</div>
	{:else if !err}
		<p class="label">Loading…</p>
	{/if}
</div>

<style>
	.crumb:hover {
		text-decoration: underline;
	}
	.sub {
		margin: 10px 0 0;
		font-size: 13px;
		color: var(--grey-2);
	}
	.sub strong {
		color: var(--ink);
	}
	.actions {
		align-items: center;
	}
	.kpis .k {
		font-family: var(--font-head);
		font-weight: 600;
		font-size: 22px;
		margin-top: 6px;
	}
	.card-h {
		display: flex;
		justify-content: space-between;
		align-items: center;
	}
	.card-h h2 {
		font-size: 14px;
		font-family: var(--font-body);
		font-weight: 400;
		letter-spacing: 0.08em;
		color: var(--grey-2);
	}
	.row-actions {
		display: flex;
		gap: 8px;
	}
	.soc {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
	}
	.soc li {
		display: grid;
		grid-template-columns: 28px 90px minmax(0, 1fr) auto;
		align-items: center;
		gap: 8px;
		padding: 8px 0;
		border-bottom: 1px solid var(--grey-1);
	}
	.soc li:last-child {
		border-bottom: 0;
	}
	.pl {
		font-size: 12px;
		font-weight: 500;
	}
	.url {
		font-size: 13px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.url:hover {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.fo,
	.hint {
		font-size: 12px;
		color: var(--grey-2);
		font-variant-numeric: tabular-nums;
	}
	.reach {
		margin: 0;
		font-size: 12px;
		color: var(--grey-2);
	}
	.reach strong {
		color: var(--ink);
	}
	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 8px 16px;
		margin: 0;
		font-size: 13px;
	}
	dt {
		color: var(--grey-2);
		display: flex;
		align-items: center;
	}
	dd {
		margin: 0;
		text-align: right;
	}
	.ap {
		margin: 0;
		font-size: 14px;
	}
	.msg {
		white-space: pre-wrap;
	}
	@media (max-width: 560px) {
		.soc li {
			grid-template-columns: 28px minmax(0, 1fr);
		}
		.pl,
		.fo {
			display: none;
		}
	}
</style>
