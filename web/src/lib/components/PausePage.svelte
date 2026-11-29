<script lang="ts">
	import Logo from './Logo.svelte';
	import NewsletterForm from './NewsletterForm.svelte';
	import type { PublicSettings } from '$lib/types';

	// Holding page while the store is paused (PLAN 66). Served with 503 + Retry-After by hooks.server.ts.
	let { pause }: { pause: PublicSettings['pause'] } = $props();
</script>

<svelte:head>
	<title>{pause.headline} | Southstar</title>
	<meta name="robots" content="noindex" />
</svelte:head>

<main class="paused">
	<div class="inner">
		<span class="logo" aria-label="Southstar"><Logo /></span>
		<h1>{pause.headline}</h1>
		{#if pause.message}<p class="msg">{pause.message}</p>{/if}
		{#if pause.newsletter}
			<div class="form">
				<NewsletterForm source="paused" />
			</div>
		{/if}
		<nav class="legal" aria-label="Legal">
			<a href="/legal/privacy">Privacy Policy</a>
			<a href="/legal/terms">Terms &amp; Conditions</a>
		</nav>
	</div>
</main>

<style>
	.paused {
		min-height: 100svh;
		display: grid;
		place-items: center;
		padding: 48px var(--gutter);
		background: var(--white);
		color: var(--ink);
		text-align: center;
	}
	.inner {
		width: min(560px, 100%);
		display: grid;
		justify-items: center;
		gap: 24px;
	}
	.logo {
		display: block;
		width: 160px;
	}
	.logo :global(svg) {
		width: 100%;
		height: auto;
	}
	h1 {
		font-size: clamp(40px, 8vw, 84px);
		line-height: 0.95;
		margin: 0;
	}
	.msg {
		margin: 0;
		max-width: 44ch;
		color: var(--grey-2);
		font-size: 17px;
		white-space: pre-line;
	}
	.form {
		width: 100%;
		text-align: left;
	}
	.legal {
		display: flex;
		gap: 20px;
		font-size: 11px;
		font-weight: 500;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--grey-2);
	}
	.legal a:hover {
		color: var(--ink);
	}
</style>
