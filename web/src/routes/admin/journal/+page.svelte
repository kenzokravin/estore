<script lang="ts">
	import { goto } from '$app/navigation';
	import { load } from '$lib/admin/mock';

	let { data } = $props();

	type Row = { id: string; slug: string; title: string; status: string; published_at: string | null };
	let rows = $state<Row[]>([]);
	let err = $state<string | null>(null);

	$effect(() => {
		load<{ items: Row[] }>('/posts', data.demo)
			.then((r) => (rows = r.items))
			.catch((e) => (err = e.message));
	});
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Content</p><h1>Journal</h1></div>
		<div class="actions"><a class="btn a-btn" href="/admin/journal/new">New Post</a></div>
	</header>
	{#if err}<p class="notice err">{err}</p>{/if}
	<table class="a-table">
		<thead><tr><th>Title</th><th>Status</th><th>Publish Date</th></tr></thead>
		<tbody>
			{#each rows as r (r.id)}
				<tr class="click" onclick={() => goto(`/admin/journal/${r.id}`)}>
					<td><a href="/admin/journal/{r.id}">{r.title}</a></td>
					<td><span class="pill {r.status}">{r.status}</span></td>
					<td class="mono">{r.published_at ? new Date(r.published_at).toLocaleString('en-AU', { dateStyle: 'medium', timeStyle: 'short' }) : '—'}</td>
				</tr>
			{:else}
				<tr><td colspan="3" class="a-empty">No posts yet.</td></tr>
			{/each}
		</tbody>
	</table>
</div>
