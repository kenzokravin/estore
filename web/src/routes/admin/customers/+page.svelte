<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import MultiSelect from '$lib/admin/MultiSelect.svelte';
	import { SEGMENT_TERM } from '$lib/admin/glossary';
	import { goto } from '$app/navigation';
	import { load } from '$lib/admin/mock';
	import { qs } from '$lib/admin/api';
	import { aud, date, num } from '$lib/admin/fmt';

	let { data } = $props();

	type Row = { id: string; email: string; name: string | null; orders: number; ltv_aud: number; last_order_at: string | null; first_channel: string | null; segment: string; newsletter: boolean };
	let rows = $state<Row[]>([]);
	let total = $state(0);
	let segments = $state<{ segment: string; count: number }[]>([]);
	let q = $state('');
	let segs = $state<string[]>([]);
	const segment = $derived(segs.join(','));
	const segTerms = $derived(segments.map((s) => SEGMENT_TERM[s.segment]).filter(Boolean));
	let channel = $state('');
	let nl = $state('');
	let pg = $state(1);
	let err = $state<string | null>(null);

	$effect(() => {
		load<{ items: Row[]; total: number; segments: typeof segments }>(`/customers${qs({ q, segment, channel, newsletter: nl, page: pg })}`, data.demo)
			.then((r) => {
				const t = q.toLowerCase();
				rows = r.items.filter((c) => (!segs.length || segs.includes(c.segment)) && (!t || c.email.includes(t) || (c.name ?? '').toLowerCase().includes(t)) && (!channel || c.first_channel === channel) && (!nl || String(c.newsletter) === nl));
				total = r.total;
				segments = r.segments;
			})
			.catch((e) => (err = e.message));
	});
</script>

<div class="a-page wide">
	<header class="a-head">
		<div><p class="label">Customers · {num(total)}</p><h1>Customers</h1></div>
		<div class="actions"><a class="btn ghost a-btn" href="/api/admin/customers.csv{qs({ segment })}">Export CSV</a></div>
	</header>

	<div class="a-filters">
		<label class="field"><span>Search</span><input bind:value={q} placeholder="Email or name" /></label>
		<div class="field">
			<span>Segment<Info term="rfm" more={segTerms} /></span>
			<MultiSelect label="Segment" placeholder="All Segments" bind:selected={() => segs, (v) => ((segs = v), (pg = 1))} options={segments.map((s) => ({ value: s.segment, count: s.count }))} />
		</div>
		<label class="field">
			<span>First Channel<Info term="first_touch" /></span>
			<select bind:value={channel}><option value="">All</option>{#each ['Instagram', 'Organic Search', 'TikTok', 'AI Assistant', 'Agentic', 'Affiliate', 'Newsletter', 'Direct'] as c (c)}<option>{c}</option>{/each}</select>
		</label>
		<label class="field"><span>Newsletter</span><select bind:value={nl}><option value="">Any</option><option value="true">Subscribed</option><option value="false">Not Subscribed</option></select></label>
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}
	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>Customer</th><th>Segment</th><th class="r">Orders</th><th class="r">LTV<Info term="customer_ltv" /></th><th>Last Order</th><th>First Channel<Info term="first_touch" /></th><th>Newsletter</th></tr></thead>
			<tbody>
				{#each rows as c (c.id)}
					<tr class="click" onclick={() => goto(`/admin/customers/${c.id}`)}>
						<td><a href="/admin/customers/{c.id}">{c.name ?? c.email}</a><br /><span class="mono label">{c.email}</span></td>
						<td><span class="pill" class:on={c.segment === 'Champions'} class:draft={c.segment === 'At Risk' || c.segment === "Can't Lose"}>{c.segment}</span></td>
						<td class="r mono">{c.orders}</td>
						<td class="r mono">{aud(c.ltv_aud)}</td>
						<td class="mono">{date(c.last_order_at)}</td>
						<td>{c.first_channel ?? '—'}</td>
						<td>{c.newsletter ? 'Yes' : '—'}</td>
					</tr>
				{:else}
					<tr><td colspan="7" class="a-empty">No customers match.</td></tr>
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

<style>
	.wide {
		max-width: 1440px;
	}
</style>
