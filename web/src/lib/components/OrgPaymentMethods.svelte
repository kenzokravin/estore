<script lang="ts">
	// PLAN 52: org-level methods (card + BECS Direct Debit). Only org admins add / remove / set default;
	// buyers see them so they can pay. Card and bank details go straight to Stripe (Payment Element).
	import { onMount, tick } from 'svelte';
	import { env } from '$env/dynamic/public';
	import MethodTile from './MethodTile.svelte';
	import Reauth from './Reauth.svelte';
	import { call, ApiFail } from '$lib/client';
	import { api, methodName, payErr, type OrgMethods, type SavedMethod } from '$lib/payments';

	let { email }: { email: string } = $props();

	let data = $state<OrgMethods | null>(null);
	let msg = $state<{ ok: boolean; text: string } | null>(null);
	let busy = $state(false);
	let adding = $state<null | 'card' | 'au_becs_debit'>(null);
	let mountEl = $state<HTMLDivElement | null>(null);
	let ready = $state(false);
	let confirming = $state<SavedMethod | null>(null);
	let needReauth = $state(false);
	let stripeRef: { confirm: () => Promise<void>; destroy: () => void } | null = null;

	async function refresh() {
		try {
			data = await api.orgMethods();
		} catch (e) {
			msg = { ok: false, text: payErr(e, 'Can’t load payment methods.') };
		}
	}
	onMount(refresh);

	function closeAdd() {
		stripeRef?.destroy();
		stripeRef = null;
		adding = null;
		ready = false;
	}

	async function startAdd(kind: 'card' | 'au_becs_debit') {
		closeAdd();
		msg = null;
		busy = true;
		try {
			// Server first: no Stripe customer / SetupIntent → nothing to mount (graceful payments_unavailable).
			const si = await call<{ client_secret: string }>('POST', '/api/operator/payment-methods/setup', { type: kind });
			const key = env.PUBLIC_STRIPE_PUBLISHABLE_KEY;
			if (!key) throw new ApiFail(422, 'payments_unavailable', 'Payments aren’t configured yet');
			adding = kind;
			await tick();
			const { loadStripe } = await import('@stripe/stripe-js');
			const stripe = await loadStripe(key);
			if (!stripe || !mountEl) throw new Error('Stripe failed to load');
			const elements = stripe.elements({
				clientSecret: si.client_secret,
				appearance: {
					theme: 'flat',
					variables: { fontFamily: 'Poppins, system-ui, sans-serif', colorPrimary: '#0a0a0a', borderRadius: '2px', colorText: '#0a0a0a' }
				}
			});
			const el = elements.create('payment', { layout: 'tabs' });
			el.mount(mountEl);
			el.on('ready', () => (ready = true));
			stripeRef = {
				destroy: () => el.destroy(),
				confirm: async () => {
					const r = await stripe.confirmSetup({
						elements,
						redirect: 'if_required',
						confirmParams: { return_url: `${location.origin}/account/operator?added=1` }
					});
					if (r.error) throw new ApiFail(422, 'stripe', r.error.message ?? 'Couldn’t save that method');
					await call('POST', '/api/operator/payment-methods/sync', { setup_intent: r.setupIntent.id });
				}
			};
		} catch (e) {
			closeAdd();
			msg = { ok: false, text: payErr(e, 'Couldn’t start adding a payment method.') };
		} finally {
			busy = false;
		}
	}

	async function save() {
		if (!stripeRef) return;
		busy = true;
		msg = null;
		try {
			const kind = adding;
			await stripeRef.confirm();
			closeAdd();
			await refresh();
			msg = { ok: true, text: `${kind === 'au_becs_debit' ? 'Bank account' : 'Card'} saved. Your org admins have been emailed.` };
		} catch (e) {
			msg = { ok: false, text: payErr(e) };
		} finally {
			busy = false;
		}
	}

	async function makeDefault(m: SavedMethod) {
		busy = true;
		try {
			await call('POST', `/api/operator/payment-methods/${m.id}/default`);
			await refresh();
		} catch (e) {
			msg = { ok: false, text: payErr(e) };
		} finally {
			busy = false;
		}
	}

	async function remove() {
		const m = confirming;
		if (!m) return;
		busy = true;
		try {
			await call('DELETE', `/api/operator/payment-methods/${m.id}`);
			confirming = null;
			await refresh();
			msg = { ok: true, text: `${methodName(m)} removed. Your org admins have been emailed.` };
		} catch (e) {
			if (e instanceof ApiFail && e.code === 'reauth_required') needReauth = true;
			else msg = { ok: false, text: payErr(e) };
		} finally {
			busy = false;
		}
	}
</script>

<section class="pm" aria-labelledby="pm-h">
	<div class="head">
		<h2 id="pm-h" class="h">Payment Methods</h2>
		{#if data?.can_manage && !adding}
			<div class="row">
				<button class="btn ghost sm" disabled={busy} onclick={() => startAdd('card')}>Add Card</button>
				<button class="btn ghost sm" disabled={busy} onclick={() => startAdd('au_becs_debit')}>Add Bank Account</button>
			</div>
		{/if}
	</div>
	<p class="hint">
		Shared by everyone in your organisation for reorders.{#if data?.invoice_terms}{` Net ${data.invoice_terms} invoice terms stay available.`}{/if}{#if data && !data.can_manage}{' Only an org admin can add or remove methods.'}{/if}
	</p>
	{#if msg}<p class="notice" class:ok={msg.ok} class:err={!msg.ok} role="status">{msg.text}</p>{/if}

	{#if adding}
		<div class="add">
			<p class="label">{adding === 'card' ? 'New Card' : 'New Bank Account (BECS Direct Debit)'}</p>
			{#if adding === 'au_becs_debit' && data}
				<div class="mandate">
					<p class="label">Direct Debit Request</p>
					<p>{data.becs_mandate.text}</p>
					<p><a href={data.becs_mandate.agreement_url} target="_blank" rel="noopener noreferrer">Read the Direct Debit Request Service Agreement</a></p>
				</div>
			{/if}
			<div class="mount" bind:this={mountEl}>{#if !ready}<p class="label">Loading secure form…</p>{/if}</div>
			<div class="row">
				<button class="btn" disabled={busy || !ready} onclick={save}>{busy ? 'Saving…' : adding === 'au_becs_debit' ? 'Accept & Save Account' : 'Save Card'}</button>
				<button class="btn ghost" onclick={closeAdd}>Cancel</button>
			</div>
		</div>
	{/if}

	{#if data}
		{#if data.items.length}
			<ul class="list">
				{#each data.items as m (m.id)}
					<li>
						<MethodTile {m}>
							{#snippet actions()}
								{#if data?.can_manage}
									{#if !m.is_default}<button class="btn ghost sm" disabled={busy} onclick={() => makeDefault(m)}>Set Default</button>{/if}
									<button class="btn ghost sm" disabled={busy} onclick={() => ((confirming = m), (needReauth = false))}>Remove</button>
								{/if}
							{/snippet}
						</MethodTile>
						{#if confirming?.id === m.id}
							<div class="confirm">
								{#if needReauth}
									<Reauth {email} next="/account/operator" ondone={() => ((needReauth = false), remove())} oncancel={() => (confirming = null)} />
								{:else}
									<p>Remove <strong>{methodName(m)}{m.last4 ? ` •••• ${m.last4}` : ''}</strong> for everyone in your organisation?</p>
									<div class="row">
										<button class="btn" disabled={busy} onclick={remove}>Remove Method</button>
										<button class="btn ghost" onclick={() => (confirming = null)}>Keep It</button>
									</div>
								{/if}
							</div>
						{/if}
					</li>
				{/each}
			</ul>
		{:else if !adding}
			<p class="empty">No saved methods yet.{#if data.can_manage} Add a card or an Australian bank account to reorder in one click.{/if}</p>
		{/if}
	{/if}
</section>

<style>
	.head {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
	}
	.h {
		font-size: 28px;
		margin: 0;
	}
	.hint {
		color: var(--grey-2);
		font-size: 14px;
		margin: 8px 0 16px;
	}
	.row {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}
	.sm {
		height: 36px;
		padding: 0 14px;
	}
	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 8px;
	}
	.add {
		border: var(--rule-ink);
		padding: 20px;
		display: grid;
		gap: 16px;
		margin-bottom: 16px;
	}
	.add > .label {
		margin: 0;
	}
	.mandate {
		background: var(--grey-1);
		padding: 16px;
		font-size: 13px;
		display: grid;
		gap: 8px;
	}
	.mandate p {
		margin: 0;
	}
	.mandate a {
		text-decoration: underline;
	}
	.mount {
		min-height: 120px;
	}
	.confirm {
		border: var(--rule);
		border-top: 0;
		padding: 16px;
		display: grid;
		gap: 12px;
	}
	.confirm p {
		margin: 0;
	}
	.empty {
		background: var(--grey-1);
		padding: 20px;
		margin: 0;
		font-size: 14px;
	}
</style>
