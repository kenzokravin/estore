<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';

	let {
		open = $bindable(false),
		label,
		variant = 'sheet',
		children
	}: { open?: boolean; label: string; variant?: 'sheet' | 'full'; children: Snippet } = $props();

	let dialog = $state<HTMLDialogElement | null>(null);

	// Native <dialog>: focus trap, Escape, inert background and focus return come for free.
	$effect(() => {
		if (!dialog) return;
		if (open && !dialog.open) {
			dialog.showModal();
			const prev = document.body.style.overflow;
			document.body.style.overflow = 'hidden';
			return () => {
				document.body.style.overflow = prev;
			};
		}
		if (!open && dialog.open) dialog.close();
	});

	function backdrop(e: MouseEvent) {
		if (e.target === dialog) open = false;
	}
</script>

<dialog bind:this={dialog} class={variant} aria-label={label} onclose={() => (open = false)} onclick={backdrop}>
	{#if open}
		<div class="inner">
			{#if variant === 'sheet'}
				<header>
					<h2 class="h">{label}</h2>
					<button type="button" class="x" aria-label="Close" onclick={() => (open = false)}><Icon name="close" size={18} /></button>
				</header>
			{:else}
				<button type="button" class="x float" aria-label="Close" onclick={() => (open = false)}><Icon name="close" size={22} /></button>
			{/if}
			{@render children()}
		</div>
	{/if}
</dialog>

<style>
	dialog {
		padding: 0;
		border: 0;
		color: var(--ink);
		background: var(--white);
		max-width: none;
		max-height: none;
	}
	dialog::backdrop {
		background: rgba(10, 10, 10, 0.45);
		animation: fade var(--dur) var(--ease);
	}
	.sheet {
		width: min(640px, calc(100vw - 32px));
		max-height: min(720px, calc(100dvh - 48px));
		margin: auto;
		border: var(--rule-ink);
		animation: rise var(--dur-slow) var(--ease);
	}
	.sheet .inner {
		padding: 0 24px 24px;
	}
	header {
		position: sticky;
		top: 0;
		z-index: 1;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		background: var(--white);
		padding: 16px 0 14px;
		margin-bottom: 18px;
		border-bottom: var(--rule-ink);
	}
	header h2 {
		font-size: 22px;
		line-height: 1.1;
	}
	.x {
		flex: none;
		width: 40px;
		height: 40px;
		margin-right: -10px;
		display: grid;
		place-items: center;
		border: 0;
		background: none;
		color: inherit;
		cursor: pointer;
	}
	.full {
		width: 100vw;
		height: 100dvh;
		margin: 0;
		animation: fade var(--dur) var(--ease);
	}
	.full .inner {
		height: 100%;
	}
	.x.float {
		position: absolute;
		top: 8px;
		right: 18px;
		z-index: 3;
		width: 48px;
		height: 48px;
		background: var(--white);
	}
	@media (max-width: 640px) {
		.sheet {
			width: 100vw;
			max-width: 100vw;
			margin: auto 0 0;
			max-height: 88dvh;
			border-width: 1px 0 0;
		}
		.sheet .inner {
			padding: 0 16px 24px;
		}
	}
	@keyframes fade {
		from {
			opacity: 0;
		}
	}
	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(12px);
		}
	}
</style>
