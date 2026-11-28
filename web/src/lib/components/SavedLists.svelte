<script lang="ts">
	// PLAN 53: named templates of variant × qty ("Crew Uniform Pack"). Any org member can manage them.
	import { call, ApiFail } from '$lib/client';
	import { optionsLabel, type OrderList } from '$lib/payments';

	let { lists = $bindable([]) }: { lists: OrderList[] } = $props();

	let open = $state<string | null>(null);
	let draft = $state<Record<string, number>>({});
	let rename = $state('');
	let msg = $state<{ ok: boolean; text: string } | null>(null);
	let busy = $state(false);
	let deleting = $state<string | null>(null);

	function toggle(l: OrderList) {
		if (open === l.id) {
			open = null;
			return;
		}
		open = l.id;
		rename = l.name;
		draft = Object.fromEntries(l.items.map((i) => [i.variant_id, i.qty]));
		deleting = null;
	}

	async function save(l: OrderList) {
		busy = true;
		msg = null;
		try {
			const items = Object.entries(draft)
				.filter(([, q]) => q > 0)
				.map(([variant_id, qty]) => ({ variant_id, qty }));
			const r = await call<{ items: OrderList[] }>('PUT', `/api/operator/lists/${l.id}`, { name: rename.trim() !== l.name ? rename : undefined, items });
			lists = r.items;
			msg = { ok: true, text: 'List saved.' };
		} catch (e) {
			msg = { ok: false, text: e instanceof ApiFail ? e.message : 'Couldn’t save the list.' };
		} finally {
			busy = false;
		}
	}

	async function remove(l: OrderList) {
		busy = true;
		try {
			await call('DELETE', `/api/operator/lists/${l.id}`);
			lists = lists.filter((x) => x.id !== l.id);
			open = null;
			msg = { ok: true, text: `“${l.name}” deleted.` };
		} catch (e) {
			msg = { ok: false, text: e instanceof ApiFail ? e.message : 'Couldn’t delete the list.' };
		} finally {
			busy = false;
			deleting = null;
		}
	}
</script>

<section class="lists" aria-labelledby="lists-h">
	<h2 id="lists-h" class="h">Saved Lists</h2>
	<p class="hint">Reusable packs for repeat orders. Save the grid below as a list, or save any past order.</p>
	{#if msg}<p class="notice" class:ok={msg.ok} class:err={!msg.ok} role="status">{msg.text}</p>{/if}
	{#if lists.length}
		<ul>
			{#each lists as l (l.id)}
				<li class:open={open === l.id}>
					<div class="row">
						<button class="name" aria-expanded={open === l.id} onclick={() => toggle(l)}>
							<span>{l.name}</span>
							<span class="label">{l.items.length} line{l.items.length === 1 ? '' : 's'} · {l.units} units</span>
						</button>
						<a class="btn sm" href="/account/operator/reorder?list={l.id}">Reorder</a>
					</div>
					{#if open === l.id}
						<div class="body">
							<label class="field"><span>Name</span><input bind:value={rename} maxlength="120" /></label>
							<table>
								<thead class="label"><tr><th>Item</th><th>SKU</th><th class="r">Qty</th></tr></thead>
								<tbody>
									{#each l.items as it (it.variant_id)}
										<tr class:dim={!it.active}>
											<td>{it.title}<br /><span class="label">{optionsLabel(it.options)}{#if !it.active}{' · Unavailable'}{/if}</span></td>
											<td class="label">{it.sku}</td>
											<td class="r">
												<input
													type="number"
													min="0"
													max="10000"
													inputmode="numeric"
													aria-label="{it.title} {optionsLabel(it.options)} quantity"
													value={draft[it.variant_id] ?? 0}
													oninput={(e) => (draft[it.variant_id] = Number(e.currentTarget.value) || 0)}
												/>
											</td>
										</tr>
									{/each}
								</tbody>
							</table>
							<div class="acts">
								<button class="btn" disabled={busy} onclick={() => save(l)}>Save List</button>
								{#if deleting === l.id}
									<button class="btn ghost danger" disabled={busy} onclick={() => remove(l)}>Confirm Delete</button>
									<button class="btn ghost" onclick={() => (deleting = null)}>Keep</button>
								{:else}
									<button class="btn ghost" onclick={() => (deleting = l.id)}>Delete</button>
								{/if}
							</div>
						</div>
					{/if}
				</li>
			{/each}
		</ul>
	{:else}
		<p class="empty">No saved lists yet.</p>
	{/if}
</section>

<style>
	.h {
		font-size: 28px;
		margin: 0;
	}
	.hint {
		color: var(--grey-2);
		font-size: 14px;
		margin: 8px 0 16px;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		border-top: var(--rule);
	}
	li {
		border-bottom: var(--rule);
	}
	.row {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 10px 0;
	}
	.name {
		flex: 1;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 2px;
		border: 0;
		background: none;
		padding: 0;
		text-align: left;
		font: inherit;
		font-weight: 600;
		cursor: pointer;
	}
	.name .label {
		color: var(--grey-2);
		font-weight: 400;
	}
	li.open .name > span:first-child {
		box-shadow: inset 0 -2px 0 var(--accent);
	}
	.sm {
		height: 36px;
		padding: 0 14px;
	}
	.body {
		padding: 4px 0 20px;
		display: grid;
		gap: 16px;
	}
	table {
		width: 100%;
		border-collapse: collapse;
	}
	th,
	td {
		text-align: left;
		padding: 8px 8px 8px 0;
		border-bottom: var(--rule);
		font-weight: 400;
		font-size: 14px;
	}
	.r {
		text-align: right;
	}
	td input {
		width: 72px;
		height: 40px;
		text-align: center;
		border: var(--rule);
		font: inherit;
		font-variant-numeric: tabular-nums;
	}
	.dim {
		color: var(--grey-2);
	}
	.acts {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}
	.danger {
		border-color: var(--danger);
		color: var(--danger);
	}
	.empty {
		background: var(--grey-1);
		padding: 20px;
		margin: 0;
		font-size: 14px;
	}
</style>
