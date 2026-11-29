<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { adm } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { GOOGLE_CATEGORIES, categoryLabel } from '$lib/admin/google-categories';

	let { data } = $props();

	type Row = { id: string; slug: string; title: string; description?: string | null; products: number; google_category?: number | null };
	const known = (id: number | null | undefined) => id == null || GOOGLE_CATEGORIES.some((c) => c.id === id);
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
			<div class="a-row">
				<label class="field"><span>Google Category<Info term="google_category" /></span>
					<select
						value={known(editing.google_category) ? String(editing.google_category ?? '') : 'other'}
						onchange={(e) => {
							const v = e.currentTarget.value;
							if (v !== 'other') editing!.google_category = v ? Number(v) : null;
						}}
					>
						<option value="">None</option>
						{#each GOOGLE_CATEGORIES as c (c.id)}<option value={String(c.id)}>{c.path} · {c.id}</option>{/each}
						<option value="other">Other Id…</option>
					</select>
				</label>
				<label class="field"><span>Taxonomy Id</span>
					<input
						class="mono"
						inputmode="numeric"
						value={editing.google_category ?? ''}
						onchange={(e) => {
							const v = e.currentTarget.value.trim();
							editing!.google_category = v && /^\d+$/.test(v) ? Number(v) : null;
						}}
						placeholder="e.g. 212"
					/>
				</label>
			</div>
			<div class="actions"><button class="btn a-btn">Save</button><button type="button" class="btn ghost a-btn" onclick={() => (editing = null)}>Cancel</button></div>
		</form>
	{/if}

	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>Title</th><th>Slug</th><th>Google Category<Info term="google_category" /></th><th class="r">Products</th><th></th></tr></thead>
			<tbody>
				{#each rows as r (r.id)}
					<tr>
						<td>{r.title}</td>
						<td class="mono">/collections/{r.slug}</td>
						<td>{categoryLabel(r.google_category)}</td>
						<td class="r mono">{r.products}</td>
						<td class="r">
							<button class="btn ghost a-btn" onclick={() => (editing = { ...r })}>Edit</button>
							<button class="btn ghost a-btn" onclick={() => del(r)}>Delete</button>
						</td>
					</tr>
				{:else}
					<tr><td colspan="5" class="a-empty">No collections.</td></tr>
				{/each}
			</tbody>
		</table>
	</div>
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
