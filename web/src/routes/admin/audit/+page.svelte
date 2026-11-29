<script lang="ts">
	import { dt } from '$lib/admin/fmt';
	import Info from '$lib/admin/Info.svelte';
	import { goto } from '$app/navigation';
	import { load } from '$lib/admin/mock';
	import { qs } from '$lib/admin/api';
	import JsonDiff from '$lib/admin/JsonDiff.svelte';
	import type { AuditEntry } from '$lib/types';

	let { data } = $props();

	$effect(() => {
		if (data.me && data.me.role !== 'superadmin') goto('/admin');
	});

	const PER = 25;
	let actor = $state('');
	let entity_type = $state('');
	let entity_id = $state('');
	let action = $state('');
	let from = $state('');
	let to = $state('');
	let pg = $state(1);
	let items = $state<AuditEntry[]>([]);
	let total = $state(0);
	let err = $state<string | null>(null);
	let open = $state<string | null>(null);

	const filters = $derived({ actor, entity_type, entity_id, action, from, to });
	const query = $derived(qs({ ...filters, page: pg, per_page: PER }));
	const pages = $derived(Math.max(1, Math.ceil(total / PER)));

	$effect(() => {
		load<{ items: AuditEntry[]; total: number }>(`/audit${query}`, data.demo)
			.then((r) => ((items = r.items), (total = r.total)))
			.catch((e) => (err = e.message));
	});

	const reset = () => (pg = 1);
	const link = (a: AuditEntry) =>
		({ product: `/admin/products/${a.entity_id}`, order: `/admin/orders/${a.entity_id}`, discount: `/admin/discounts/${a.entity_id}`, post: `/admin/journal/${a.entity_id}` })[a.entity_type];
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Owner Only · {total} entries</p><h1>Audit Log<Info term="audit_log" /></h1></div>
		<div class="actions"><a class="btn ghost a-btn" href="/api/admin/audit.csv{qs(filters)}">Export CSV</a></div>
	</header>

	<div class="a-filters">
		<label class="field"><span>Actor</span><input bind:value={actor} oninput={reset} placeholder="email" /></label>
		<label class="field">
			<span>Entity</span>
			<select bind:value={entity_type} onchange={reset}>
				<option value="">All</option>
				{#each ['product', 'order', 'discount', 'post', 'page', 'collection', 'campaign', 'subscriber', 'affiliate', 'org', 'settings', 'admin'] as t (t)}<option value={t}>{t}</option>{/each}
			</select>
		</label>
		<label class="field"><span>Entity ID</span><input bind:value={entity_id} oninput={reset} /></label>
		<label class="field"><span>Action</span><input bind:value={action} oninput={reset} placeholder="e.g. update" /></label>
		<label class="field"><span>From</span><input type="date" bind:value={from} onchange={reset} /></label>
		<label class="field"><span>To</span><input type="date" bind:value={to} onchange={reset} /></label>
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}

	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>When</th><th>Actor</th><th>Action</th><th>Entity</th><th>IP</th><th></th></tr></thead>
			<tbody>
				{#each items as a (a.id)}
					<tr class="click" onclick={() => (open = open === a.id ? null : a.id)} aria-expanded={open === a.id}>
						<td class="mono">{dt(a.at, true)}</td>
						<td>{a.actor_email ?? a.actor_type}</td>
						<td class="mono">{a.action}</td>
						<td class="mono">
							{#if link(a)}<a href={link(a)} onclick={(e) => e.stopPropagation()}>{a.entity_type}:{a.entity_id}</a>{:else}{a.entity_type}:{a.entity_id}{/if}
						</td>
						<td class="mono">{a.ip ?? '—'}</td>
						<td class="r mono">{open === a.id ? '−' : '+'}</td>
					</tr>
					{#if open === a.id}
						<tr class="exp"><td colspan="6"><JsonDiff before={a.before} after={a.after} /></td></tr>
					{/if}
				{:else}
					<tr><td colspan="6" class="a-empty">No entries match.</td></tr>
				{/each}
			</tbody>
		</table>
	</div>

	<div class="a-pager">
		<button class="btn ghost a-btn" disabled={pg <= 1} onclick={() => pg--}>Prev</button>
		<span>Page {pg} / {pages}</span>
		<button class="btn ghost a-btn" disabled={pg >= pages} onclick={() => pg++}>Next</button>
	</div>
</div>

<style>
	.exp td {
		background: var(--grey-1);
		padding: 12px;
	}
</style>
