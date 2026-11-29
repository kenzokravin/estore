<script lang="ts">
	import type { Snippet } from 'svelte';
	let {
		kicker,
		title,
		lede,
		wide = false,
		children
	}: { kicker?: string; title: string; lede?: string | null; /** match .wrap.wide content below */ wide?: boolean; children?: Snippet } = $props();
</script>

<header class="ph wrap" class:wide>
	{#if kicker}<p class="label">{kicker}</p>{/if}
	<h1>{title}</h1>
	{#if lede}<p class="lede">{lede}</p>{/if}
	{@render children?.()}
</header>

<style>
	.ph {
		padding-top: clamp(48px, 8vw, 112px);
		padding-bottom: clamp(28px, 4vw, 48px);
	}
	.label {
		margin-bottom: 16px;
	}
	h1 {
		font-size: clamp(44px, 8vw, 120px);
	}
	.lede {
		margin: 20px 0 0;
		max-width: 56ch;
		color: var(--grey-2);
		font-size: 18px;
	}
</style>
