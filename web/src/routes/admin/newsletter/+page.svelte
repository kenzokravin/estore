<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { goto } from '$app/navigation';
	import { load } from '$lib/admin/mock';

	let { data } = $props();
	type Row = { id: string; subject: string; segment: string; status: string; sent_at: string | null; opens: number | null; clicks: number | null };
	let rows = $state<Row[]>([]);
	let err = $state<string | null>(null);

	$effect(() => {
		load<{ items: Row[] }>('/campaigns', data.demo)
			.then((r) => (rows = r.items))
			.catch((e) => (err = e.message));
	});
	const pct = (n: number | null) => (n == null ? '—' : `${(n * 100).toFixed(1)}%`);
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
	<table class="a-table">
		<thead><tr><th>Subject</th><th>Segment<Info term="nl_segment" /></th><th>Status</th><th>Sent</th><th class="r">Opens<Info term="open_rate" /></th><th class="r">Clicks<Info term="click_rate" /></th></tr></thead>
		<tbody>
			{#each rows as r (r.id)}
				<tr class="click" onclick={() => goto(`/admin/newsletter/${r.id}`)}>
					<td><a href="/admin/newsletter/{r.id}">{r.subject}</a></td>
					<td><span class="pill">{r.segment}</span></td>
					<td><span class="pill {r.status}">{r.status}</span></td>
					<td class="mono">{r.sent_at ? new Date(r.sent_at).toLocaleDateString('en-AU') : '—'}</td>
					<td class="r mono">{pct(r.opens)}</td>
					<td class="r mono">{pct(r.clicks)}</td>
				</tr>
			{:else}
				<tr><td colspan="6" class="a-empty">No campaigns yet.</td></tr>
			{/each}
		</tbody>
	</table>
</div>
