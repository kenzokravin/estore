<script lang="ts">
	import type { Crumb } from '$lib/journal';
	let { items }: { items: Crumb[] } = $props();
</script>

<nav class="crumbs wrap" aria-label="Breadcrumb">
	<ol class="label">
		{#each items as c, i (c.href)}
			<li>
				{#if i === items.length - 1}<span aria-current="page">{c.name}</span>{:else}<a href={c.href}>{c.name}</a>{/if}
			</li>
		{/each}
	</ol>
</nav>

<style>
	.crumbs {
		padding-top: 24px;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 4px 0;
	}
	li + li::before {
		content: '/';
		padding: 0 10px;
		color: var(--grey-3);
	}
	a {
		color: var(--grey-2);
		transition: color var(--dur-fast) var(--ease);
	}
	a:hover {
		color: var(--ink);
	}
	[aria-current] {
		color: var(--ink);
	}
	@media (prefers-reduced-motion: reduce) {
		a {
			transition: none;
		}
	}
</style>
