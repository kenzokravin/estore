<script lang="ts">
	import { adm } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import SizeChart from '$lib/components/SizeChart.svelte';
	import type { SizeChart as Chart } from '$lib/types';

	let { data } = $props();

	type Row = { id: string; name: string; data: Chart; products: number; updated_at?: string };
	type Draft = { id?: string; name: string; unit: 'cm' | 'in'; columns: string[]; rows: string[][]; lengths: boolean[] };

	let rows = $state<Row[]>([]);
	let err = $state<string | null>(null);
	let ok = $state<string | null>(null);
	let editing = $state<Draft | null>(null);
	let saving = $state(false);

	const refresh = () =>
		load<{ items: Row[] }>('/size-charts', data.demo)
			.then((r) => (rows = r.items))
			.catch((e) => (err = e.message));
	$effect(() => {
		refresh();
	});

	function blank(): Draft {
		return {
			name: '',
			unit: 'cm',
			columns: ['Size', 'Chest', 'Length'],
			rows: ['S', 'M', 'L', 'XL'].map((s) => [s, '', '']),
			lengths: [false, true, true]
		};
	}
	function edit(r: Row) {
		const d = r.data;
		const auto = d.columns.map((_, i) => i > 0);
		editing = {
			id: r.id,
			name: r.name,
			unit: d.unit,
			columns: [...d.columns],
			rows: d.rows.map((x) => [...x]),
			lengths: d.length_columns ? d.columns.map((_, i) => d.length_columns!.includes(i)) : auto
		};
		ok = null;
	}

	const preview = $derived<Chart | null>(
		editing
			? {
					unit: editing.unit,
					columns: editing.columns,
					rows: editing.rows,
					length_columns: editing.lengths.flatMap((l, i) => (l ? [i] : []))
				}
			: null
	);

	function addColumn() {
		if (!editing || editing.columns.length >= 12) return;
		editing.columns.push('');
		editing.lengths.push(true);
		for (const r of editing.rows) r.push('');
	}
	function removeColumn(i: number) {
		if (!editing || editing.columns.length <= 1) return;
		editing.columns.splice(i, 1);
		editing.lengths.splice(i, 1);
		for (const r of editing.rows) r.splice(i, 1);
	}
	function addRow() {
		if (!editing || editing.rows.length >= 40) return;
		editing.rows.push(editing.columns.map(() => ''));
	}

	async function save(e: SubmitEvent) {
		e.preventDefault();
		if (!editing || !preview) return;
		saving = true;
		err = null;
		try {
			const body = { name: editing.name, data: preview };
			if (editing.id) await adm.put(`/size-charts/${editing.id}`, body);
			else await adm.post('/size-charts', body);
			ok = `Saved “${editing.name}”`;
			editing = null;
			refresh();
		} catch (x) {
			err = (x as Error).message;
		} finally {
			saving = false;
		}
	}

	async function del(r: Row) {
		const used = r.products ? ` ${r.products} product${r.products === 1 ? '' : 's'} will no longer show a size chart.` : '';
		if (!confirm(`Delete size chart “${r.name}”?${used}`)) return;
		try {
			await adm.del(`/size-charts/${r.id}`);
			refresh();
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label">Catalogue</p><h1>Size Charts</h1></div>
		<div class="actions"><button class="btn a-btn" onclick={() => ((editing = blank()), (ok = null))}>New Size Chart</button></div>
	</header>
	{#if err}<p class="notice err" role="alert">{err}</p>{/if}
	{#if ok}<p class="notice ok" role="status">{ok}</p>{/if}

	{#if editing}
		<form class="a-card ed" onsubmit={save}>
			<h2>{editing.id ? 'Edit' : 'New'} Size Chart</h2>
			<div class="a-row">
				<label class="field"><span>Name</span><input required bind:value={editing.name} placeholder="Men's Tops" /></label>
				<label class="field"><span>Values Entered In</span>
					<select bind:value={editing.unit}><option value="cm">Centimetres</option><option value="in">Inches</option></select>
				</label>
			</div>
			<p class="hint">First column is the size label. Tick “Length” on columns the storefront should convert when shoppers switch cm/in (leave off for weights, volumes, etc). Ranges like 96–101 are fine.</p>
			<div class="scroll">
				<table class="grid">
					<thead>
						<tr>
							{#each editing.columns as _, i (i)}
								<th>
									<input class="input sm" bind:value={editing.columns[i]} placeholder="Column" aria-label="Column {i + 1} name" required />
									<div class="colctl">
										{#if i > 0}<label class="check"><input type="checkbox" bind:checked={editing.lengths[i]} /> Length</label>{/if}
										{#if editing.columns.length > 1}<button type="button" class="link" onclick={() => removeColumn(i)} aria-label="Remove column {i + 1}">Remove</button>{/if}
									</div>
								</th>
							{/each}
							<th><button type="button" class="btn ghost a-btn" onclick={addColumn}>+ Column</button></th>
						</tr>
					</thead>
					<tbody>
						{#each editing.rows as row, r (r)}
							<tr>
								{#each row as _, i (i)}
									<td><input class="input sm" bind:value={row[i]} aria-label="Row {r + 1}, {editing.columns[i] || `column ${i + 1}`}" /></td>
								{/each}
								<td><button type="button" class="link" onclick={() => editing!.rows.splice(r, 1)} aria-label="Remove row {r + 1}" disabled={editing.rows.length <= 1}>Remove</button></td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<div><button type="button" class="btn ghost a-btn" onclick={addRow}>+ Row</button></div>

			{#if preview && preview.rows.length}
				<div class="preview">
					<p class="label">Storefront Preview</p>
					<SizeChart chart={preview} />
				</div>
			{/if}

			<div class="actions">
				<button class="btn a-btn" disabled={saving}>{saving ? 'Saving…' : 'Save'}</button>
				<button type="button" class="btn ghost a-btn" onclick={() => (editing = null)}>Cancel</button>
			</div>
		</form>
	{/if}

	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>Name</th><th>Columns</th><th class="r">Rows</th><th class="r">Products</th><th></th></tr></thead>
			<tbody>
				{#each rows as r (r.id)}
					<tr>
						<td>{r.name}</td>
						<td class="mono">{r.data.columns.join(' · ')} ({r.data.unit})</td>
						<td class="r mono">{r.data.rows.length}</td>
						<td class="r mono">{r.products}</td>
						<td class="r">
							<button class="btn ghost a-btn" onclick={() => edit(r)}>Edit</button>
							<button class="btn ghost a-btn" onclick={() => del(r)}>Delete</button>
						</td>
					</tr>
				{:else}
					<tr><td colspan="5" class="a-empty">No size charts yet.</td></tr>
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
	.hint {
		font-size: 12px;
		color: var(--grey-2);
		margin: 0;
	}
	.scroll {
		overflow-x: auto;
	}
	.grid {
		border-collapse: collapse;
	}
	.grid th,
	.grid td {
		padding: 0 6px 6px 0;
		vertical-align: top;
		text-align: left;
		font-weight: 400;
	}
	.input.sm {
		height: 32px;
		padding: 0 8px;
		font-size: 13px;
		min-width: 96px;
		width: 100%;
	}
	.colctl {
		display: flex;
		gap: 10px;
		align-items: center;
		padding-top: 4px;
		font-size: 11px;
	}
	.check {
		display: inline-flex;
		gap: 4px;
		align-items: center;
	}
	.link {
		background: none;
		border: 0;
		padding: 0;
		text-decoration: underline;
		cursor: pointer;
		font-size: 11px;
		color: var(--grey-2);
	}
	.preview {
		border-top: 1px solid var(--grey-3);
		padding-top: 14px;
		max-width: 640px;
	}
</style>
