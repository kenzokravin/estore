<script lang="ts">
	import { onMount } from 'svelte';
	import Seo from '$lib/components/Seo.svelte';
	import Star from '$lib/components/Star.svelte';
	import { markSubscribed } from '$lib/newsletter';

	onMount(markSubscribed);
</script>

<Seo title="Welcome To The Crew" noindex />

<section class="wrap ok">
	<span class="star"><Star /></span>
	<p class="label">Subscription Confirmed</p>
	<h1>Welcome To<br />The Crew</h1>
	<p class="lede">Your 10% welcome code is in your inbox. One code per order, valid on your first purchase.</p>
	<a class="btn" href="/shop">Shop Now</a>
</section>

<style>
	.ok {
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
