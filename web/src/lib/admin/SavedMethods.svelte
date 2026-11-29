<script lang="ts">
	// Org detail / customer profile: saved methods (brand / last4 / expiry only, PLAN 51–55).
	// Superadmins can remove one (S21 step-up via `adm`), which detaches it in Stripe and is audited.
	import Info from './Info.svelte';
	import { adm } from './api';
	import { date } from './fmt';
	import { methodName, methodKind, expiry, type SavedMethod } from '$lib/payments';

	let { org, customer }: { org?: string; customer?: string } = $props();

	let items = $state<SavedMethod[]>([]);
	let canRemove = $state(false);
	let err = $state<string | null>(null);
	let msg = $state<string | null>(null);
	let confirming = $state<string | null>(null);
	let busy = $state(false);

	const q = $derived(org ? `org_id=${org}` : `customer_id=${customer}`);
	$effect(() => {
		const query = q;
		adm
			.get<{ items: SavedMethod[]; can_remove: boolean }>(`/payment-methods?${query}`)
			.then((r) => ((items = r.items), (canRemove = r.can_remove)))
			.catch((e) => (err = e.message));
	});

	async function remove(m: SavedMethod) {
		busy = true;
		err = null;
		try {
			await adm.del(`/payment-methods/${m.id}`);
			items = items.filter((x) => x.id !== m.id);
			msg = `${methodName(m)}${m.last4 ? ` •••• ${m.last4}` : ''} removed and detached in Stripe.`;
		} catch (e) {
			err = (e as Error).message;
		} finally {
			busy = false;
			confirming = null;
		}
	}
</script>

<section class="a-card">
	<h2>Saved Payment Methods<Info term="saved_method" more={org ? ['becs_debit'] : []} /></h2>
	{#if err}<p class="notice err">{err}</p>{/if}
	{#if msg}<p class="notice ok">{msg}</p>{/if}
	{#if items.length}
		<div class="a-scroll">
			<table class="a-table">
				<tbody>
					{#each items as m (m.id)}
						<tr>
							<td>
								<strong>{methodName(m)}</strong>{#if m.last4}<span class="mono">{` •••• ${m.last4}`}</span>{/if}<br />
								<span class="mono label">{methodKind(m)}{#if expiry(m)}{` · Exp ${expiry(m)}`}{/if}{` · Added ${date(m.created_at)}`}</span>
							</td>
							<td>
								{#if m.is_default}<span class="pill on">Default</span>{/if}
								{#if m.expired}<span class="pill bad">Expired</span>{:else if m.expiring}<span class="pill draft">Expiring</span>{/if}
								{#if m.mandate_failed_at}<span class="pill bad" title={m.mandate_failure ?? ''}>Debit Failed</span>{/if}
							</td>
							<td class="r">
								{#if canRemove}
									{#if confirming === m.id}
										<button class="btn a-btn" disabled={busy} onclick={() => remove(m)}>Confirm Remove</button>
										<button class="btn ghost a-btn" onclick={() => (confirming = null)}>Keep</button>
									{:else}
										<button class="btn ghost a-btn" onclick={() => (confirming = m.id)}>Remove</button>
									{/if}
								{/if}
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{:else if !err}
		<p class="empty">None saved.</p>
	{/if}
</section>

<style>
	.empty {
		margin: 0;
		font-size: 13px;
		color: var(--grey-2);
	}
	.pill.bad {
		border-color: var(--danger);
		color: var(--danger);
	}
	td .pill + .pill {
		margin-left: 4px;
	}
</style>
