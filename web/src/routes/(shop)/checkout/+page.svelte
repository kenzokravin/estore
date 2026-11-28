<script lang="ts">
	import { onMount } from 'svelte';
	import { loadStripe } from '@stripe/stripe-js';
	import { env } from '$env/dynamic/public';
	import Seo from '$lib/components/Seo.svelte';
	import { call, ApiFail } from '$lib/client';
	import { cart } from '$lib/cart.svelte';

	let { data } = $props();

	let mount = $state<HTMLDivElement | null>(null);
	let status = $state<'loading' | 'ready' | 'error'>('loading');
	let message = $state('');

	onMount(() => {
		let destroy: (() => void) | undefined;
		(async () => {
			const key = env.PUBLIC_STRIPE_PUBLISHABLE_KEY;
			if (!key) {
				status = 'error';
				message = 'Checkout is not configured yet.';
				return;
			}
			try {
				const { client_secret } = await call<{ client_secret: string }>('POST', '/api/checkout', { currency: data.currency });
				const stripe = await loadStripe(key);
				if (!stripe) throw new Error('Stripe failed to load');
				const checkout = await stripe.initEmbeddedCheckout({ fetchClientSecret: async () => client_secret });
				if (mount) checkout.mount(mount);
				destroy = () => checkout.destroy();
				status = 'ready';
			} catch (e) {
				status = 'error';
				message = e instanceof ApiFail ? e.message : 'Checkout is unavailable right now. Please try again shortly.';
			}
		})();
		return () => destroy?.();
	});
</script>

<Seo title="Checkout" noindex />

<div class="wrap co">
	<header>
		<p class="label">Secure Checkout</p>
		<h1>Checkout</h1>
		{#if cart.cart}<p class="mono total">{cart.count} items · {cart.cart.total.formatted}</p>{/if}
	</header>

	{#if status === 'loading'}<p class="label">Loading secure checkout…</p>{/if}
	{#if status === 'error'}
		<div class="notice err" role="alert">
			<p>{message}</p>
			<a class="btn ghost" href="/cart">Back To Cart</a>
		</div>
	{/if}
	<div class="mount" bind:this={mount}></div>

	<p class="fine">AU shipping only. Ordering from overseas? <a href="/contact?topic=international">Contact us</a> and we’ll arrange it.</p>
</div>

<style>
	.co {
		max-width: 1080px;
		padding-top: clamp(32px, 5vw, 64px);
	}
	header {
		padding-bottom: 24px;
		margin-bottom: 32px;
		border-bottom: var(--rule-ink);
	}
	header .label {
		margin-bottom: 12px;
	}
	h1 {
		font-size: clamp(40px, 6vw, 80px);
	}
	.total {
		margin: 12px 0 0;
	}
	.mount {
		min-height: 200px;
	}
	.notice p {
		margin-bottom: 14px;
	}
	.fine {
		margin-top: 32px;
		font-size: 13px;
		color: var(--grey-2);
	}
	.fine a {
		text-decoration: underline;
	}
</style>
