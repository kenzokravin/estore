<script lang="ts">
	import { qs } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { dt } from '$lib/admin/fmt';

	let { data } = $props();
	type L = { id: string; at: string; subject_type: 'admin' | 'customer'; email: string; ip: string; ua: string; success: boolean };
	let items = $state<L[]>([]);
	let total = $state(0);
	let subject = $state('');
	let success = $state('');
	let q = $state('');
	let pg = $state(1);
	let err = $state<string | null>(null);

	$effect(() => {
		load<{ items: L[]; total: number }>(`/logins${qs({ subject_type: subject, success, q, page: pg })}`, data.demo)
			.then((r) => ((items = r.items.filter((l) => (!subject || l.subject_type === subject) && (!success || String(l.success) === success) && (!q || l.email.includes(q) || l.ip.includes(q)))), (total = r.total)))
			.catch((e) => (err = e.message));
	});
	const failures = $derived(items.filter((l) => !l.success).length);
</script>

<div class="a-page">
	<header class="a-head"><div><p class="label">System · {total} events</p><h1>Login History</h1></div></header>
	<div class="a-filters">
		<label class="field"><span>Who</span><select bind:value={subject}><option value="">All</option><option value="admin">Admins</option><option value="customer">Customers</option></select></label>
		<label class="field"><span>Result</span><select bind:value={success}><option value="">All</option><option value="true">Success</option><option value="false">Failed</option></select></label>
		<label class="field"><span>Email or IP</span><input bind:value={q} /></label>
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}
	{#if failures >= 3}<p class="notice err">{failures} failed logins on this page — check for credential stuffing. Login is rate-limited per IP.</p>{/if}
	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>When</th><th>Who</th><th>Email</th><th>IP</th><th>Device</th><th>Result</th></tr></thead>
			<tbody>
				{#each items as l (l.id)}
					<tr class:loss={!l.success}>
						<td class="mono">{dt(l.at)}</td>
						<td><span class="pill">{l.subject_type}</span></td>
						<td class="mono">{l.email}</td>
						<td class="mono">{l.ip}</td>
						<td>{l.ua}</td>
						<td>{#if l.success}<span class="label">OK</span>{:else}<span class="flag loss">Failed</span>{/if}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
	<div class="a-pager">
		<button class="btn ghost a-btn" disabled={pg <= 1} onclick={() => pg--}>Prev</button>
		<span>Page {pg}</span>
		<button class="btn ghost a-btn" disabled={items.length < 15} onclick={() => pg++}>Next</button>
	</div>
</div>
