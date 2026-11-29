<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { adm } from '../api';
	import { load } from '../mock';
	import { CURRENCIES } from '$lib/currency';

	let { demo, writable }: { demo: boolean; writable: boolean } = $props();
	type S = { id?: string; name: string; contact: string; email: string; currency: string; lead_days: number };
	let items = $state<S[]>([]);
	let edit = $state<S | null>(null);
	let err = $state<string | null>(null);
	let tick = $state(0);
	$effect(() => {
		void tick;
		load<{ items: S[] }>('/suppliers', demo)
			.then((r) => (items = r.items))
			.catch((e) => (err = e.message));
	});
	async function save(e: SubmitEvent) {
		e.preventDefault();
		if (!edit) return;
		try {
			if (edit.id) await adm.put(`/suppliers/${edit.id}`, edit);
			else await adm.post('/suppliers', edit);
			edit = null;
			tick++;
		} catch (x) {
			err = (x as Error).message;
		}
	}
	async function del(s: S) {
		if (!confirm(`Delete supplier ${s.name}? Existing POs keep their history.`)) return;
		try {
			await adm.del(`/suppliers/${s.id}`);
			tick++;
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

{#if writable}<div class="a-filters"><button class="btn a-btn" onclick={() => (edit = { name: '', contact: '', email: '', currency: 'USD', lead_days: 30 })}>Add Supplier</button></div>{/if}
{#if err}<p class="notice err">{err}</p>{/if}
{#if edit}
	<form class="a-card ed" onsubmit={save}>
		<h2>{edit.id ? 'Edit' : 'New'} Supplier</h2>
		<div class="a-row">
			<label class="field"><span>Name</span><input required bind:value={edit.name} /></label>
			<label class="field"><span>Contact</span><input bind:value={edit.contact} /></label>
			<label class="field"><span>Email</span><input type="email" bind:value={edit.email} /></label>
		</div>
		<div class="a-row">
			<label class="field"><span>Currency</span><select bind:value={edit.currency}>{#each CURRENCIES as c (c)}<option>{c}</option>{/each}<option>CNY</option><option>INR</option><option>VND</option></select></label>
			<label class="field"><span>Lead Time (Days)<Info term="lead_time" /></span><input type="number" min="0" bind:value={edit.lead_days} /></label>
		</div>
		<div class="row"><button class="btn a-btn">Save</button><button type="button" class="btn ghost a-btn" onclick={() => (edit = null)}>Cancel</button></div>
	</form>
{/if}
<div class="a-scroll">
	<table class="a-table">
		<thead><tr><th>Name</th><th>Contact</th><th>Email</th><th>Currency</th><th class="r">Lead Days<Info term="lead_time" /></th><th></th></tr></thead>
		<tbody>
			{#each items as s (s.id)}
				<tr>
					<td>{s.name}</td><td>{s.contact}</td><td class="mono">{s.email}</td><td class="mono">{s.currency}</td><td class="r mono">{s.lead_days}</td>
					<td class="r">{#if writable}<button class="btn ghost a-btn" onclick={() => (edit = { ...s })}>Edit</button> <button class="btn ghost a-btn" onclick={() => del(s)}>Delete</button>{/if}</td>
				</tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.ed {
		margin-bottom: 20px;
	}
	.row {
		display: flex;
		gap: 8px;
	}
</style>
