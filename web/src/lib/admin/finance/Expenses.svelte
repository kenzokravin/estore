<script lang="ts">
	import { date } from '$lib/admin/fmt';
	import Info from '$lib/admin/Info.svelte';
	import { adm, qs, upload } from '../api';
	import { load } from '../mock';
	import { aud, cents, dollars } from '../fmt';

	let { demo, from, to, writable }: { demo: boolean; from: string; to: string; writable: boolean } = $props();

	type E = {
		id?: string;
		date: string;
		supplier: string;
		category: string;
		description: string;
		amount_aud: number;
		gst_aud: number;
		gst_claimable: boolean;
		channel: string | null;
		receipt_url: string | null;
		recurring: 'monthly' | null;
	};
	let items = $state<E[]>([]);
	let sum = $state(0);
	let cats = $state<string[]>([]);
	let category = $state('');
	let err = $state<string | null>(null);
	let edit = $state<E | null>(null);
	let tick = $state(0);

	const CHANNELS = ['Instagram', 'TikTok', 'YouTube', 'Facebook', 'Organic Search', 'Affiliate', 'Newsletter', 'AI Assistant'];

	$effect(() => {
		void tick;
		load<{ items: E[]; sum_aud: number }>(`/expenses${qs({ from, to, category })}`, demo)
			.then((x) => ((items = category ? x.items.filter((e) => e.category === category) : x.items), (sum = x.sum_aud)))
			.catch((e) => (err = e.message));
	});
	$effect(() => {
		load<{ items: string[] }>('/expense-categories', demo).then((x) => (cats = x.items)).catch(() => {});
	});

	const blank = (): E => ({ date: new Date().toISOString().slice(0, 10), supplier: '', category: 'Advertising', description: '', amount_aud: 0, gst_aud: 0, gst_claimable: true, channel: null, receipt_url: null, recurring: null });
	// GST-inclusive AU default: GST = amount / 11
	const autoGst = () => edit && (edit.gst_aud = edit.gst_claimable ? Math.round(edit.amount_aud / 11) : 0);

	async function onReceipt(e: Event) {
		const f = (e.currentTarget as HTMLInputElement).files?.[0];
		if (!f || !edit) return;
		try {
			edit.receipt_url = (await upload(f)).url;
		} catch (x) {
			err = (x as Error).message;
		}
	}
	async function save(e: SubmitEvent) {
		e.preventDefault();
		if (!edit) return;
		try {
			if (edit.id) await adm.put(`/expenses/${edit.id}`, edit);
			else await adm.post('/expenses', edit);
			edit = null;
			tick++;
		} catch (x) {
			err = (x as Error).message;
		}
	}
	async function del(x: E) {
		if (!confirm(`Delete expense “${x.description}”?`)) return;
		try {
			await adm.del(`/expenses/${x.id}`);
			tick++;
		} catch (y) {
			err = (y as Error).message;
		}
	}
</script>

<div class="a-filters">
	<label class="field"><span>Category</span><select bind:value={category}><option value="">All</option>{#each cats as c (c)}<option>{c}</option>{/each}</select></label>
	<span class="sum mono">Total {aud(sum)}</span>
	{#if writable}<button class="btn a-btn" onclick={() => (edit = blank())}>Add Expense</button>{/if}
</div>
{#if err}<p class="notice err">{err}</p>{/if}

{#if edit}
	<form class="a-card ed" onsubmit={save}>
		<h2>{edit.id ? 'Edit' : 'New'} Expense</h2>
		<div class="a-row">
			<label class="field"><span>Date</span><input type="date" required bind:value={edit.date} /></label>
			<label class="field"><span>Supplier</span><input required bind:value={edit.supplier} /></label>
			<label class="field"><span>Category</span><select bind:value={edit.category}>{#each cats as c (c)}<option>{c}</option>{/each}</select></label>
		</div>
		<label class="field"><span>Description</span><input required bind:value={edit.description} /></label>
		<div class="a-row">
			<label class="field"><span>Amount Inc GST (AUD)</span><input inputmode="decimal" required value={dollars(edit.amount_aud)} onchange={(e) => ((edit!.amount_aud = cents(e.currentTarget.value) ?? 0), autoGst())} /></label>
			<label class="field"><span>GST (AUD)<Info term="gst_amount" /></span><input inputmode="decimal" value={dollars(edit.gst_aud)} onchange={(e) => (edit!.gst_aud = cents(e.currentTarget.value) ?? 0)} /></label>
			<label class="field">
				<span>Channel (for CAC)<Info term="expense_channel" /></span>
				<select value={edit.channel ?? ''} onchange={(e) => (edit!.channel = e.currentTarget.value || null)}><option value="">None</option>{#each CHANNELS as c (c)}<option>{c}</option>{/each}</select>
			</label>
		</div>
		<div class="flags">
			<label class="check"><input type="checkbox" bind:checked={edit.gst_claimable} onchange={autoGst} /> GST claimable (1B)<Info term="gst_claimable" /></label>
			<label class="check"><input type="checkbox" checked={edit.recurring === 'monthly'} onchange={(e) => (edit!.recurring = e.currentTarget.checked ? 'monthly' : null)} /> Repeats monthly<Info term="recurring" /></label>
			<label class="btn ghost a-btn up"><input type="file" accept="image/*,application/pdf" hidden onchange={onReceipt} />{edit.receipt_url ? 'Replace Receipt' : 'Upload Receipt'}</label>
			{#if edit.receipt_url}<a href={edit.receipt_url} target="_blank" rel="noopener" class="mono">receipt</a>{/if}
		</div>
		<div class="flags"><button class="btn a-btn">Save</button><button type="button" class="btn ghost a-btn" onclick={() => (edit = null)}>Cancel</button></div>
	</form>
{/if}

<div class="a-scroll">
	<table class="a-table">
		<thead><tr><th>Date</th><th>Supplier</th><th>Category</th><th>Description</th><th>Channel<Info term="expense_channel" /></th><th class="r">Amount</th><th class="r">GST<Info term="gst_claimable" /></th><th></th></tr></thead>
		<tbody>
			{#each items as x (x.id)}
				<tr>
					<td class="mono">{date(x.date)}</td>
					<td>{x.supplier}</td>
					<td><span class="pill">{x.category}</span></td>
					<td>{x.description}{#if x.recurring}<span class="label"> · monthly</span>{/if}{#if x.receipt_url}<a class="label" href={x.receipt_url} target="_blank" rel="noopener"> · receipt</a>{/if}</td>
					<td>{x.channel ?? '—'}</td>
					<td class="r mono">{aud(x.amount_aud)}</td>
					<td class="r mono">{x.gst_claimable ? aud(x.gst_aud) : 'n/a'}</td>
					<td class="r">
						{#if writable}<button class="btn ghost a-btn" onclick={() => (edit = { ...x })}>Edit</button> <button class="btn ghost a-btn" onclick={() => del(x)}>Delete</button>{/if}
					</td>
				</tr>
			{:else}
				<tr><td colspan="8" class="a-empty">No expenses in this period.</td></tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.sum {
		margin-left: auto;
		align-self: center;
		font-size: 13px;
	}
	.ed {
		margin-bottom: 20px;
	}
	.flags {
		display: flex;
		gap: 16px;
		align-items: center;
		flex-wrap: wrap;
	}
	.up {
		cursor: pointer;
	}
</style>
