<script lang="ts">
	import { onMount } from 'svelte';
	import Seo from '$lib/components/Seo.svelte';
	import Star from '$lib/components/Star.svelte';
	import { cart } from '$lib/cart.svelte';

	let { data } = $props();
	const ok = $derived(data.status === 'complete' || data.status === 'paid');

	onMount(() => {
		if (ok) cart.load();
	});
</script>

<Seo title={ok ? 'Order Confirmed' : 'Order Status'} noindex />

<section class="wrap done">
	{#if ok}
		<span class="star"><Star /></span>
		<p class="label">Order {data.order_number ?? ''}</p>
		<h1>Thanks — You’re<br />All Set</h1>
		<p class="lede">A receipt is on its way to your inbox. We’ll email tracking as soon as it ships.</p>
	{:else if data.status === 'open'}
		<p class="label">Payment Incomplete</p>
		<h1>Not Quite</h1>
		<p class="lede">Your payment didn’t go through. Your cart is saved.</p>
		<a class="btn" href="/checkout">Try Again</a>
	{:else}
		<p class="label">Order Status</p>
		<h1>Processing</h1>
		<p class="lede">We’re confirming your order. Check your email for a receipt shortly.</p>
	{/if}
	<a class="btn ghost" href="/shop">Keep Shopping</a>
</section>

<style>
	.done {
		padding-block: clamp(64px, 12vw, 160px);
		display: grid;
		gap: 20px;
		justify-items: start;
	}
	.star {
		color: var(--accent);
		font-size: 40px;
	}
	h1 {
		font-size: clamp(44px, 8vw, 112px);
	}
	.lede {
		color: var(--grey-2);
		font-size: 18px;
		max-width: 48ch;
	}
</style>
