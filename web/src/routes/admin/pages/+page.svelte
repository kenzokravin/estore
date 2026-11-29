<script lang="ts">
	import { date } from '$lib/admin/fmt';
	import { goto } from '$app/navigation';
	import { load } from '$lib/admin/mock';

	let { data } = $props();
	type Row = { id: string; slug: string; title: string; updated_at: string };
	let rows = $state<Row[]>([]);
	let err = $state<string | null>(null);

	$effect(() => {
		load<{ items: Row[] }>('/pages', data.demo)
			.then((r) => (rows = r.items))
			.catch((e) => (err = e.message));
	});

	const url = (slug: string) => (slug === 'about' ? '/about' : `/legal/${slug}`);
</script>

<div class="a-page">
	<header class="a-head"><div><p class="label">Content</p><h1>Pages</h1></div></header>
	{#if err}<p class="notice err">{err}</p>{/if}
	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>Title</th><th>URL</th><th>Updated</th></tr></thead>
			<tbody>
				{#each rows as r (r.slug)}
					<tr class="click" onclick={() => goto(`/admin/pages/${r.slug}`)}>
						<td><a href="/admin/pages/{r.slug}">{r.title}</a></td>
						<td class="mono">{url(r.slug)}</td>
						<td class="mono">{date(r.updated_at)}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
</div>
