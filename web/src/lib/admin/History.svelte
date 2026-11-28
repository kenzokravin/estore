<script lang="ts">
	import type { AuditEntry } from '$lib/types';
	import { qs } from './api';
	import { load } from './mock';
	import JsonDiff from './JsonDiff.svelte';

	let { entityType, entityId, demo }: { entityType: string; entityId: string; demo: boolean } = $props();

	let items = $state<AuditEntry[] | null>(null);
	let err = $state<string | null>(null);
	let open = $state<string | null>(null);

	$effect(() => {
		if (!entityId || entityId === 'new') {
			items = [];
			return;
		}
		load<{ items: AuditEntry[] }>(`/audit${qs({ entity_type: entityType, entity_id: entityId, per_page: 10 })}`, demo)
			.then((r) => (items = r.items.slice(0, 10)))
			.catch((e) => (err = e.status === 403 || e.status === 404 ? 'Owner only.' : e.message));
	});
</script>

<section class="a-card">
	<h2>History</h2>
	{#if err}
		<p class="muted">{err}</p>
	{:else if !items}
		<p class="muted">Loading…</p>
	{:else if !items.length}
		<p class="muted">No changes yet.</p>
	{:else}
		<ol>
			{#each items as a (a.id)}
				<li>
					<button type="button" onclick={() => (open = open === a.id ? null : a.id)} aria-expanded={open === a.id}>
						<span class="act">{a.action}</span>
						<span class="who">{a.actor_email ?? a.actor_type} · {new Date(a.at).toLocaleString('en-AU', { dateStyle: 'short', timeStyle: 'short' })}</span>
					</button>
					{#if open === a.id}<div class="d"><JsonDiff before={a.before} after={a.after} /></div>{/if}
				</li>
			{/each}
		</ol>
	{/if}
</section>

<style>
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li {
		border-top: 1px solid var(--grey-3);
	}
	button {
		width: 100%;
		text-align: left;
		background: none;
		border: 0;
		padding: 8px 0;
		cursor: pointer;
		display: grid;
		gap: 2px;
	}
	.act {
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 12px;
	}
	.who {
		font-size: 11px;
		color: var(--grey-2);
	}
	.d {
		padding-bottom: 10px;
	}
	.muted {
		color: var(--grey-2);
		font-size: 13px;
		margin: 0;
	}
</style>
