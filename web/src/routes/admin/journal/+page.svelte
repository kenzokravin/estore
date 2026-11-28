<script lang="ts">
	import { goto } from '$app/navigation';
	import Info from '$lib/admin/Info.svelte';
	import { load } from '$lib/admin/mock';
	import { adm, qs } from '$lib/admin/api';

	let { data } = $props();

	type Status = 'published' | 'draft' | 'archived' | 'scheduled';
	type Row = { id: string; slug: string; title: string; status: Status; published_at: string | null };
	type Counts = Record<'all' | Status, number>;
	const FILTERS: { key: '' | Status; label: string }[] = [
		{ key: '', label: 'All' },
		{ key: 'published', label: 'Published' },
		{ key: 'draft', label: 'Draft' },
		{ key: 'archived', label: 'Archived' },
		{ key: 'scheduled', label: 'Scheduled' }
	];

	let rows = $state<Row[]>([]);
	let counts = $state<Counts | null>(null);
	let status = $state<'' | Status>('');
	let q = $state('');
	let err = $state<string | null>(null);
	let note = $state<string | null>(null);
	let busy = $state<string | null>(null);
	let tick = $state(0);

	$effect(() => {
		void tick;
		load<{ items: Row[]; total: number; counts?: Counts }>(`/posts${qs({ q, status })}`, data.demo)
			.then((r) => ((rows = r.items), (counts = r.counts ?? null), (err = null)))
			.catch((e) => (err = e.message));
	});

	async function toggle(r: Row, e: Event) {
		e.stopPropagation();
		busy = r.id;
		err = note = null;
		const archive = r.status !== 'archived';
		try {
			await adm.post(`/posts/${r.id}/${archive ? 'archive' : 'unarchive'}`);
			note = archive ? `“${r.title}” archived — still live at /journal/${r.slug}, out of the main list and RSS.` : `“${r.title}” is back in the Journal.`;
			tick++;
		} catch (x) {
			err = (x as Error).message;
		} finally {
			busy = null;
		}
	}

	const live = (r: Row) => r.status === 'published' && !!r.published_at && new Date(r.published_at) <= new Date();
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Content{counts ? ` · ${counts.all}` : ''}</p><h1>Journal</h1></div>
		<div class="actions"><a class="btn a-btn" href="/admin/journal/new">New Post</a></div>
	</header>

	<div class="a-filters">
		<div class="seg" role="group" aria-label="Status">
			{#each FILTERS as f (f.key)}
				<button type="button" class:on={status === f.key} aria-pressed={status === f.key} onclick={() => (status = f.key)}>
					{f.label}{#if counts}<span class="n">{counts[f.key || 'all']}</span>{/if}
				</button>
			{/each}
		</div>
		<span class="info"><Info term="archived_post" /></span>
		<label class="field"><span>Search</span><input bind:value={q} placeholder="Title" /></label>
	</div>

	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if note}<p class="notice ok" role="status">{note}</p>{/if}
	<table class="a-table">
		<thead><tr><th>Title</th><th>Status</th><th>Publish Date</th><th class="r">Actions</th></tr></thead>
		<tbody>
			{#each rows as r (r.id)}
				<tr class="click" onclick={() => goto(`/admin/journal/${r.id}`)}>
					<td><a href="/admin/journal/{r.id}">{r.title}</a></td>
					<td><span class="pill {r.status}">{r.status}</span></td>
					<td class="mono">{r.published_at ? new Date(r.published_at).toLocaleString('en-AU', { dateStyle: 'medium', timeStyle: 'short' }) : '—'}</td>
					<td class="r">
						{#if r.status === 'archived'}
							<button class="btn ghost a-btn sm" disabled={busy === r.id} onclick={(e) => toggle(r, e)}>Unarchive</button>
						{:else if live(r)}
							<button class="btn ghost a-btn sm" disabled={busy === r.id} onclick={(e) => toggle(r, e)}>Archive</button>
						{/if}
					</td>
				</tr>
			{:else}
				<tr><td colspan="4" class="a-empty">{status || q ? 'No posts match.' : 'No posts yet.'}</td></tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.seg {
		display: flex;
		flex-wrap: wrap;
		border: 1px solid var(--grey-3);
	}
	.seg button {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 36px;
		padding: 0 14px;
		border: 0;
		background: var(--white);
		color: var(--ink);
		font: 500 12px/1 var(--font-body);
		letter-spacing: 0.06em;
		text-transform: uppercase;
		cursor: pointer;
		transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
	}
	.seg button + button {
		border-left: 1px solid var(--grey-3);
	}
	.seg button:hover {
		background: var(--grey-1);
	}
	.seg button.on {
		background: var(--ink);
		color: var(--white);
	}
	.n {
		font-variant-numeric: tabular-nums;
		color: var(--grey-2);
	}
	.on .n {
		color: var(--grey-3);
	}
	.info {
		align-self: center;
	}
	.sm {
		height: 28px;
		padding: 0 10px;
		font-size: 11px;
	}
	td.r {
		white-space: nowrap;
	}
	@media (prefers-reduced-motion: reduce) {
		.seg button {
			transition: none;
		}
	}
</style>
