<script lang="ts">
	import { date } from '$lib/admin/fmt';
	import Info from '$lib/admin/Info.svelte';
	import { load } from '$lib/admin/mock';
	import { adm, qs } from '$lib/admin/api';
	import SubscriberStats from '$lib/admin/SubscriberStats.svelte';

	let { data } = $props();
	type Row = { id: string; email: string; status: string; source: string; created_at: string };
	let rows = $state<Row[]>([]);
	let total = $state(0);
	let q = $state('');
	let status = $state('');
	let pg = $state(1);
	let err = $state<string | null>(null);

	const refresh = () =>
		load<{ items: Row[]; total: number }>(`/subscribers${qs({ q, status, page: pg })}`, data.demo)
			.then((r) => ((rows = r.items), (total = r.total)))
			.catch((e) => (err = e.message));
	$effect(() => {
		void [q, status, pg];
		refresh();
	});

	async function unsub(r: Row) {
		if (!confirm(`Unsubscribe ${r.email}?`)) return;
		try {
			await adm.del(`/subscribers/${r.id}`);
			refresh();
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Marketing · {total.toLocaleString()}</p><h1>Subscribers</h1></div>
		<div class="actions"><a class="btn ghost a-btn" href="/api/admin/subscribers.csv">Export CSV</a></div>
	</header>
	{#if !data.demo}<SubscriberStats />{/if}
	<div class="a-filters">
		<label class="field"><span>Search</span><input bind:value={q} oninput={() => (pg = 1)} /></label>
		<label class="field">
			<span>Status<Info term="double_opt_in" /></span>
			<select bind:value={status} onchange={() => (pg = 1)}><option value="">All</option><option value="confirmed">Confirmed</option><option value="pending">Pending</option><option value="unsubscribed">Unsubscribed</option></select>
		</label>
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}
	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>Email</th><th>Status</th><th>Source</th><th>Joined</th><th></th></tr></thead>
			<tbody>
				{#each rows as r (r.id)}
					<tr>
						<td>{r.email}</td>
						<td><span class="pill {r.status}">{r.status}</span></td>
						<td class="mono">{r.source}</td>
						<td class="mono">{date(r.created_at)}</td>
						<td class="r">{#if r.status !== 'unsubscribed'}<button class="btn ghost a-btn" onclick={() => unsub(r)}>Unsubscribe</button>{/if}</td>
					</tr>
				{:else}
					<tr><td colspan="5" class="a-empty">No subscribers.</td></tr>
				{/each}
			</tbody>
		</table>
	</div>
	<div class="a-pager">
		<button class="btn ghost a-btn" disabled={pg <= 1} onclick={() => pg--}>Prev</button>
		<span>Page {pg}</span>
		<button class="btn ghost a-btn" disabled={rows.length < 20} onclick={() => pg++}>Next</button>
	</div>
</div>
