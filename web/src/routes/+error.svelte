<script lang="ts">
	import { page } from '$app/state';
	import Star from '$lib/components/Star.svelte';
	import Logo from '$lib/components/Logo.svelte';
</script>

<svelte:head>
	<title>{page.status === 404 ? 'Not Found' : 'Error'} | Southstar</title>
	<meta name="robots" content="noindex" />
</svelte:head>

<div class="err">
	<a class="logo" href="/" aria-label="Southstar home"><Logo /></a>
	<div class="body">
		<span class="star"><Star /></span>
		<p class="label">Error {page.status}</p>
		<h1>{page.status === 404 ? 'Off The Chart' : 'Rough Water'}</h1>
		<p class="lede">
			{page.status === 404 ? 'We couldn’t find that page. It may have moved or sailed off.' : 'Something went wrong on our end. Try again shortly.'}
		</p>
		<div class="cta">
			<a class="btn" href="/">Home</a>
			<a class="btn ghost" href="/shop">Shop</a>
		</div>
	</div>
</div>

<style>
	.err {
		min-height: 100svh;
		display: grid;
		grid-template-rows: auto 1fr;
		padding: 24px var(--gutter);
	}
	.logo {
		height: 15px;
		width: 99px;
		display: block;
	}
	.body {
		align-self: center;
		display: grid;
		gap: 18px;
		justify-items: start;
	}
	.star {
		color: var(--accent);
		font-size: 40px;
	}
	h1 {
		font-size: clamp(48px, 10vw, 160px);
	}
	.lede {
		color: var(--grey-2);
		font-size: 18px;
	}
	.cta {
		display: flex;
		gap: 10px;
	}
</style>
