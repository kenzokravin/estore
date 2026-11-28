<script lang="ts">
	import { page } from '$app/state';
	import { fade, fly } from 'svelte/transition';
	import { isExcluded, markDismissed, shouldShowPopup } from '$lib/newsletter';
	import NewsletterForm from './NewsletterForm.svelte';
	import Star from './Star.svelte';
	import Icon from './Icon.svelte';

	let open = $state(false);
	let armed = false;
	let dialog = $state<HTMLDivElement | null>(null);

	$effect(() => {
		if (armed || isExcluded(page.url.pathname) || !shouldShowPopup()) return;
		armed = true;
		const show = () => {
			cleanup();
			if (!isExcluded(location.pathname) && shouldShowPopup()) open = true;
		};
		const timer = setTimeout(show, 8000);
		const onScroll = () => {
			const h = document.documentElement;
			if ((h.scrollTop + innerHeight) / h.scrollHeight >= 0.5) show();
		};
		window.addEventListener('scroll', onScroll, { passive: true });
		function cleanup() {
			clearTimeout(timer);
			window.removeEventListener('scroll', onScroll);
		}
		return cleanup;
	});

	$effect(() => {
		if (isExcluded(page.url.pathname)) open = false;
	});

	$effect(() => {
		if (open) dialog?.focus();
	});

	function close() {
		open = false;
		markDismissed();
	}
</script>

<svelte:window onkeydown={(e) => open && e.key === 'Escape' && close()} />

{#if open}
	<div class="scrim" transition:fade={{ duration: 200 }} onclick={close} role="presentation"></div>
	<div
		class="pop"
		role="dialog"
		aria-modal="true"
		aria-labelledby="pop-title"
		tabindex="-1"
		bind:this={dialog}
		transition:fly={{ y: 16, duration: 250 }}
	>
		<button class="x" aria-label="Close" onclick={close}><Icon name="close" /></button>
		<div class="img" aria-hidden="true">
			<img src="/placeholders/placeholder2.jpg" alt="" width="800" height="600" loading="lazy" />
		</div>
		<div class="body">
			<p class="label"><span class="star"><Star /></span> Southstar Community</p>
			<h2 id="pop-title">10% Off Your First Order</h2>
			<p class="lede">Join the crew for field notes, early access to new drops and a welcome code.</p>
			<NewsletterForm source="popup" />
		</div>
	</div>
{/if}

<style>
	.scrim {
		position: fixed;
		inset: 0;
		background: rgb(10 10 10 / 0.4);
		z-index: 90;
	}
	.pop {
		position: fixed;
		z-index: 91;
		left: 50%;
		top: 50%;
		translate: -50% -50%;
		width: min(760px, calc(100vw - 32px));
		display: grid;
		grid-template-columns: 1fr 1.2fr;
		background: var(--white);
		outline: none;
	}
	.img img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.body {
		padding: clamp(24px, 4vw, 48px);
	}
	.star {
		color: var(--accent);
	}
	h2 {
		font-size: clamp(28px, 3.4vw, 44px);
		margin: 14px 0 12px;
	}
	.lede {
		color: var(--grey-2);
		margin-bottom: 24px;
	}
	.x {
		position: absolute;
		top: 8px;
		right: 8px;
		width: 40px;
		height: 40px;
		display: grid;
		place-items: center;
		border: 0;
		background: var(--white);
		cursor: pointer;
	}
	@media (max-width: 640px) {
		.pop {
			grid-template-columns: 1fr;
			top: auto;
			bottom: 16px;
			translate: -50% 0;
		}
		.img {
			display: none;
		}
	}
</style>
