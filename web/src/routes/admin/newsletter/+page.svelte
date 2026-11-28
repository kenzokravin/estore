<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { goto } from '$app/navigation';
	import { load } from '$lib/admin/mock';
	import { aud } from '$lib/admin/fmt';

	let { data } = $props();
	type Row = {
		id: string;
		subject: string;
		segment: string;
		status: string;
		sent_at: string | null;
		opens: number | null;
		clicks: number | null;
		sends?: number;
		delivered?: number;
		opened?: number;
		unique_clicks?: number;
		unsubscribes?: number;
		revenue_aud?: number;
	};
	let rows = $state<Row[]>([]);
	let err = $state<string | null>(null);

	$effect(() => {
		load<{ items: Row[] }>('/campaigns', data.demo)
			.then((r) => (rows = r.items))
			.catch((e) => (err = e.message));
	});
	const pct = (n: number | null) => (n == null ? '—' : `${(n * 100).toFixed(1)}%`);
	const num = (n: number | undefined) => (n ?? 0).toLocaleString('en-AU');
	const money = (c: number | undefined) => aud(c ?? 0);
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Marketing</p><h1>Newsletter</h1></div>
		<div class="actions">
			<a class="btn ghost a-btn" href="/admin/subscribers">Subscribers</a>
			<a class="btn a-btn" href="/admin/newsletter/new">New Campaign</a>
		</div>
	</header>
	{#if err}<p class="notice err">{err}</p>{/if}
	<div class="scroll">
	<table class="a-table">
		<thead><tr><th>Subject</th><th>Segment<Info term="nl_segment" /></th><th>Status</th><th>Sent</th><th class="r">Recipients</th><th class="r">Delivered<Info term="bounce_rate" /></th><th class="r">Opens · Approx.<Info term="open_rate" /></th><th class="r">Unique Clicks</th><th class="r">CTR<Info term="click_rate" /></th><th class="r">Unsubs<Info term="unsubscribe_rate" /></th><th class="r">Revenue<Info term="newsletter_revenue" /></th></tr></thead>
		<tbody>
			{#each rows as r (r.id)}
				<tr class="click" onclick={() => goto(`/admin/newsletter/${r.id}`)}>
					<td><a href="/admin/newsletter/{r.id}">{r.subject}</a></td>
					<td><span class="pill">{r.segment}</span></td>
					<td><span class="pill {r.status}">{r.status}</span></td>
					<td class="mono">{r.sent_at ? new Date(r.sent_at).toLocaleDateString('en-AU') : '—'}</td>
					<td class="r mono">{num(r.sends)}</td>
					<td class="r mono">{num(r.delivered)}</td>
					<td class="r mono">{num(r.opened)} <span class="muted">{pct(r.opens)}</span></td>
					<td class="r mono">{num(r.unique_clicks)}</td>
					<td class="r mono">{pct(r.clicks)}</td>
					<td class="r mono">{num(r.unsubscribes)}</td>
					<td class="r mono">{money(r.revenue_aud)}</td>
				</tr>
			{:else}
				<tr><td colspan="11" class="a-empty">No campaigns yet.</td></tr>
			{/each}
		</tbody>
	</table>
	</div>
	<p class="foot">Opens are approximate: Apple Mail and some providers load the tracking image automatically. Clicks from link scanners are ignored. Revenue counts orders by a recipient within 7 days of clicking.</p>
</div>

<style>
	.scroll {
		overflow-x: auto;
	}
	.muted {
		color: var(--grey-2);
		margin-left: 4px;
	}
	.foot {
		margin-top: 14px;
		font-size: 12px;
		color: var(--grey-2);
	}
</style>
