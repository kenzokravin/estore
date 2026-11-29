<script lang="ts">
	import Info from '$lib/admin/Info.svelte';
	import { adm, qs } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { dt } from '$lib/admin/fmt';

	let { data } = $props();
	type W = { id: string; provider: string; event_id: string; type: string; received_at: string; processed_at: string | null; error: string | null; payload: unknown };
	let items = $state<W[]>([]);
	let total = $state(0);
	let provider = $state('');
	let type = $state('');
	let errorsOnly = $state(false);
	let pg = $state(1);
	let open = $state<string | null>(null);
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);

	$effect(() => {
		load<{ items: W[]; total: number }>(`/webhooks${qs({ provider, type, errors: errorsOnly ? 'true' : undefined, page: pg })}`, data.demo)
			.then((r) => ((items = r.items.filter((w) => (!provider || w.provider === provider) && (!type || w.type.includes(type)) && (!errorsOnly || w.error))), (total = r.total)))
			.catch((e) => (err = e.message));
	});
	async function retry(w: W) {
		try {
			await adm.post(`/webhooks/${w.id}/retry`, {});
			msg = `Re-queued ${w.event_id}`;
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

<div class="a-page wide">
	<header class="a-head"><div><p class="label">System · {total} events</p><h1>Webhooks<Info term="webhook" /></h1></div></header>
	<div class="a-filters">
		<label class="field"><span>Provider</span><select bind:value={provider}><option value="">All</option><option value="stripe">Stripe</option><option value="ses">SES</option></select></label>
		<label class="field"><span>Type</span><input bind:value={type} placeholder="e.g. charge" /></label>
		<label class="check"><input type="checkbox" bind:checked={errorsOnly} /> Errors only</label>
	</div>
	{#if err}<p class="notice err">{err}</p>{/if}
	{#if msg}<p class="notice ok">{msg}</p>{/if}
	<div class="a-scroll">
		<table class="a-table">
			<thead><tr><th>Received</th><th>Provider</th><th>Type</th><th>Event ID</th><th>Processed</th><th></th></tr></thead>
			<tbody>
				{#each items as w (w.id)}
					<tr class="click" class:loss={!!w.error} onclick={() => (open = open === w.id ? null : w.id)} aria-expanded={open === w.id}>
						<td class="mono">{dt(w.received_at)}</td>
						<td><span class="pill">{w.provider}</span></td>
						<td class="mono">{w.type}</td>
						<td class="mono">{w.event_id}</td>
						<td>{#if w.error}<span class="flag loss">Error</span>{:else if w.processed_at}<span class="label">OK</span>{:else}<span class="label">Queued</span>{/if}</td>
						<td class="r mono">{open === w.id ? '−' : '+'}</td>
					</tr>
					{#if open === w.id}
						<tr>
							<td colspan="6" class="drill">
								{#if w.error}<p class="notice err">{w.error}</p>{/if}
								<pre>{JSON.stringify(w.payload, null, 2)}</pre>
								{#if w.error}<button class="btn a-btn" onclick={() => retry(w)}>Retry Processing</button>{/if}
							</td>
						</tr>
					{/if}
				{/each}
			</tbody>
		</table>
	</div>
	<div class="a-pager">
		<button class="btn ghost a-btn" disabled={pg <= 1} onclick={() => pg--}>Prev</button>
		<span>Page {pg}</span>
		<button class="btn ghost a-btn" disabled={items.length < 12} onclick={() => pg++}>Next</button>
	</div>
</div>

<style>
	.wide {
		max-width: 1440px;
	}
	.drill {
		background: var(--grey-1);
		padding: 12px !important;
	}
	pre {
		margin: 0 0 10px;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 12px;
		white-space: pre-wrap;
		max-height: 320px;
		overflow: auto;
	}
</style>
