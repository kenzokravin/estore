<script lang="ts">
	// Compact archive list: date · title · Archived label. Used on /journal/archive.
	import type { PostSummary } from '$lib/types';
	import { shortDate } from '$lib/journal';
	let { posts }: { posts: PostSummary[] } = $props();
</script>

<ul class="rows">
	{#each posts as p (p.slug)}
		<li>
			<a href="/journal/{p.slug}">
				<time class="label" datetime={p.published_at}>{shortDate(p.published_at)}</time>
				<span class="t">{p.title}</span>
				{#if p.archived}<span class="arch label">Archived</span>{/if}
			</a>
		</li>
	{/each}
</ul>

<style>
	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li + li {
		border-top: var(--rule);
	}
	a {
		display: grid;
		grid-template-columns: 64px minmax(0, 1fr) auto;
		align-items: baseline;
		gap: 16px;
		padding: 12px 0;
	}
	.t {
		font-weight: 500;
		font-size: 16px;
		line-height: 1.3;
		transition: color var(--dur-fast) var(--ease);
	}
	a:hover .t {
		color: var(--grey-2);
	}
	.arch {
		border: 1px solid var(--grey-3);
		padding: 2px 6px;
		font-size: 10px;
	}
	@media (prefers-reduced-motion: reduce) {
		.t {
			transition: none;
		}
	}
</style>
