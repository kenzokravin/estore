<script lang="ts">
	import { aud, date } from '$lib/admin/fmt';
	import Info from '$lib/admin/Info.svelte';
	import { goto } from '$app/navigation';
	import { load } from '$lib/admin/mock';
	import { qs } from '$lib/admin/api';

	let { data } = $props();
	type Row = { id: string; code: string; kind: string; value: number; uses: number; usage_limit: number | null; active: boolean; ends_at: string | null; source: string };
	let rows = $state<Row[]>([]);
	let source = $state('');
	let err = $state<string | null>(null);

	$effect(() => {
		load<{ items: Row[] }>(`/discounts${qs({ source })}`, data.demo)
			.then((r) => (rows = source ? r.items.filter((x) => x.source === source) : r.items))
			.catch((e) => (err = e.message));
	});

	const label = (r: Row) => (r.kind === 'percent' ? `${r.value}% off` : r.kind === 'fixed' ? `${aud(r.value)} off` : 'Free shipping');
	const expired = (r: Row) => !!r.ends_at && new Date(r.ends_at) < new Date();
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Marketing</p><h1>Discount Codes</h1></div>
		<div class="actions"><a class="btn a-btn" href="/admin/discounts/new">New Code</a></div>
	</header>
	<p class="notice">One code per order<Info term="one_code" />. Welcome, affiliate and admin codes can’t be combined, and commercial operator accounts can’t use codes.</p>
	<div class="a-filters" style="margin-top:16px">
		<label class="field">
			<span>Source</span>
			<select bind:value={source}><option value="">All</option><option value="admin">Admin</option><option value="welcome">Welcome</option><option value="affiliate">Affiliate</option></select>
		</label>
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}
	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>Code</th><th>Discount</th><th>Source</th><th class="r">Uses</th><th>Ends</th><th>Status</th></tr></thead>
			<tbody>
				{#each rows as r (r.id)}
					<tr class="click" onclick={() => goto(`/admin/discounts/${r.id}`)}>
						<td class="mono"><a href="/admin/discounts/{r.id}">{r.code}</a></td>
						<td>{label(r)}</td>
						<td><span class="pill">{r.source}</span></td>
						<td class="r mono">{r.uses}{r.usage_limit ? ` / ${r.usage_limit}` : ''}</td>
						<td class="mono">{date(r.ends_at)}</td>
						<td><span class="pill" class:on={r.active && !expired(r)} class:off={!r.active || expired(r)}>{expired(r) ? 'Expired' : r.active ? 'Active' : 'Paused'}</span></td>
					</tr>
				{:else}
					<tr><td colspan="6" class="a-empty">No codes.</td></tr>
				{/each}
			</tbody>
		</table>
	</div>
</div>
