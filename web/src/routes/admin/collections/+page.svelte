<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { adm } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';

	let { data } = $props();

	type Row = { id: string; slug: string; title: string; description?: string | null; products: number };
	let rows = $state<Row[]>([]);
	let err = $state<string | null>(null);
	let editing = $state<Partial<Row> | null>(null);

	const refresh = () =>
		load<{ items: Row[] }>('/collections', data.demo)
			.then((r) => (rows = r.items))
			.catch((e) => (err = e.message));
	$effect(() => {
		refresh();
	});

	async function save(e: SubmitEvent) {
		e.preventDefault();
		if (!editing) return;
		try {
			if (editing.id) await adm.put(`/collections/${editing.id}`, editing);
			else await adm.post('/collections', editing);
			editing = null;
			refresh();
		} catch (x) {
			err = (x as Error).message;
		}
	}
	async function del(r: Row) {
		if (!confirm(`Delete collection “${r.title}”? Products are kept.`)) return;
		try {
			await adm.del(`/collections/${r.id}`);
			refresh();
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Catalogue</p><h1>Collections</h1></div>
		<div class="actions"><button class="btn a-btn" onclick={() => (editing = { title: '', slug: '', description: '' })}>New Collection</button></div>
	</header>
	{#if err}<p class="notice err">{err}</p>{/if}

	{#if editing}
		<form class="a-card ed" onsubmit={save}>
			<h2>{editing.id ? 'Edit' : 'New'} Collection</h2>
			<div class="a-row">
				<label class="field"><span>Title</span><input required bind:value={editing.title} /></label>
				<label class="field"><span>Slug<Info term="slug" /></span><input bind:value={editing.slug} placeholder="auto" /></label>
			</div>
			<label class="field"><span>Description</span><textarea bind:value={editing.description} style="min-height:80px"></textarea></label>
			<div class="actions"><button class="btn a-btn">Save</button><button type="button" class="btn ghost a-btn" onclick={() => (editing = null)}>Cancel</button></div>
		</form>
	{/if}

	<table class="a-table">
		<thead><tr><th>Title</th><th>Slug</th><th class="r">Products</th><th></th></tr></thead>
		<tbody>
			{#each rows as r (r.id)}
				<tr>
					<td>{r.title}</td>
					<td class="mono">/collections/{r.slug}</td>
					<td class="r mono">{r.products}</td>
					<td class="r">
						<button class="btn ghost a-btn" onclick={() => (editing = { ...r })}>Edit</button>
						<button class="btn ghost a-btn" onclick={() => del(r)}>Delete</button>
					</td>
				</tr>
			{:else}
				<tr><td colspan="4" class="a-empty">No collections.</td></tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.ed {
		margin-bottom: 24px;
	}
	.actions {
		display: flex;
		gap: 8px;
	}
</style>
