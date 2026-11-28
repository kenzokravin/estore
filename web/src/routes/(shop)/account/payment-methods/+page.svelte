<script lang="ts">
	import { onMount } from 'svelte';
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import MethodTile from '$lib/components/MethodTile.svelte';
	import Reauth from '$lib/components/Reauth.svelte';
	import { call, ApiFail } from '$lib/client';
	import { api, methodName, type SavedMethod } from '$lib/payments';

	let items = $state<SavedMethod[]>([]);
	let email = $state('');
	let loading = $state(true);
	let signedOut = $state(false);
	let msg = $state<{ ok: boolean; text: string } | null>(null);
	let busy = $state<string | null>(null);
	let confirming = $state<SavedMethod | null>(null);
	let needReauth = $state(false);

	async function refresh() {
		try {
			const [me, list] = await Promise.all([call<{ email: string }>('GET', '/api/account/me'), api.accountMethods()]);
			email = me.email;
			items = list.items;
		} catch (e) {
			signedOut = e instanceof ApiFail && e.status === 401;
			if (!signedOut) msg = { ok: false, text: 'Can’t load your payment methods right now.' };
		} finally {
			loading = false;
		}
	}
	onMount(refresh);

	async function makeDefault(m: SavedMethod) {
		busy = m.id;
		msg = null;
		try {
			await call('POST', `/api/account/payment-methods/${m.id}/default`);
			await refresh();
			msg = { ok: true, text: `${methodName(m)} is now your default.` };
		} catch (e) {
			msg = { ok: false, text: e instanceof ApiFail ? e.message : 'Something went wrong.' };
		} finally {
			busy = null;
		}
	}

	async function remove() {
		const m = confirming;
		if (!m) return;
		busy = m.id;
		msg = null;
		try {
			await call('DELETE', `/api/account/payment-methods/${m.id}`);
			confirming = null;
			await refresh();
			msg = { ok: true, text: `${methodName(m)}${m.last4 ? ` ending ${m.last4}` : ''} removed.` };
		} catch (e) {
			if (e instanceof ApiFail && e.code === 'reauth_required') needReauth = true;
			else msg = { ok: false, text: e instanceof ApiFail ? e.message : 'Something went wrong.' };
		} finally {
			busy = null;
		}
	}
</script>

<Seo title="Payment Methods" noindex />

<PageHead kicker="Account" title="Payment Methods" lede="Cards you saved at checkout. Card details are held by Stripe — we only keep the brand, last four digits and expiry." />

<div class="wrap">
	<p class="crumbs label"><a href="/account">Account</a> / Payment Methods</p>
	{#if loading}
		<p class="label">Loading…</p>
	{:else if signedOut}
		<p class="notice">Sign in to manage your payment methods. <a href="/account">Sign In</a></p>
	{:else}
		<div class="grid">
			<section aria-labelledby="saved-h">
				<h2 id="saved-h" class="h">Saved</h2>
				{#if msg}<p class="notice" class:ok={msg.ok} class:err={!msg.ok} role="status">{msg.text}</p>{/if}
				{#if items.length}
					<ul class="list">
						{#each items as m (m.id)}
							<li>
								<MethodTile {m}>
									{#snippet actions()}
										{#if !m.is_default}<button class="btn ghost sm" disabled={busy === m.id} onclick={() => makeDefault(m)}>Set Default</button>{/if}
										<button class="btn ghost sm" disabled={busy === m.id} onclick={() => ((confirming = m), (needReauth = false))}>Remove</button>
									{/snippet}
								</MethodTile>
								{#if confirming?.id === m.id}
									<div class="confirm">
										{#if needReauth}
											<Reauth {email} next="/account/payment-methods" ondone={() => ((needReauth = false), remove())} oncancel={() => (confirming = null)} />
										{:else}
											<p>Remove <strong>{methodName(m)}{m.last4 ? ` •••• ${m.last4}` : ''}</strong>? You can save it again at your next checkout.</p>
											<div class="row">
												<button class="btn" disabled={busy === m.id} onclick={remove}>{busy === m.id ? 'Removing…' : 'Remove Method'}</button>
												<button class="btn ghost" onclick={() => (confirming = null)}>Keep It</button>
											</div>
										{/if}
									</div>
								{/if}
							</li>
						{/each}
					</ul>
				{:else}
					<div class="empty">
						<p><strong>No saved methods yet.</strong></p>
						<p>Tick <em>Save for next time</em> when you pay at checkout and it’ll show up here.</p>
						<a class="btn ghost" href="/shop">Shop</a>
					</div>
				{/if}
			</section>
			<aside class="card">
				<p class="label">How It Works</p>
				<p>Saved cards appear at checkout so you can pay in a tap. Your default is pre-selected.</p>
				<p>Removing a card needs a quick password check if you signed in more than 15 minutes ago.</p>
				<p class="muted">Paying as a guest? Stripe Link can remember your card across stores instead.</p>
			</aside>
		</div>
	{/if}
</div>

<style>
	.crumbs {
		margin: 0 0 24px;
		color: var(--grey-2);
	}
	.crumbs a {
		color: var(--ink);
		text-decoration: underline;
	}
	.grid {
		display: grid;
		grid-template-columns: 1fr 320px;
		gap: 48px;
		border-top: var(--rule-ink);
		padding-top: 24px;
	}
	.h {
		font-size: 24px;
		margin-bottom: 16px;
	}
	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 8px;
	}
	.sm {
		height: 36px;
		padding: 0 14px;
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
	.row {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}
	.empty {
		background: var(--grey-1);
		padding: 24px;
		display: grid;
		gap: 10px;
		justify-items: start;
	}
	.empty p {
		margin: 0;
	}
	.card {
		background: var(--grey-1);
		padding: 20px;
		display: grid;
		gap: 10px;
		align-content: start;
	}
	.card p {
		margin: 0;
		font-size: 14px;
	}
	.muted {
		color: var(--grey-2);
	}
	.notice a {
		text-decoration: underline;
	}
	@media (max-width: 800px) {
		.grid {
			grid-template-columns: 1fr;
			gap: 32px;
		}
	}
</style>
