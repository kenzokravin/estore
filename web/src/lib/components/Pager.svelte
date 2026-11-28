<script lang="ts">
	// Numbered pagination for journal lists (`?page=n`, page 1 = bare path).
	let { path, page, pages }: { path: string; page: number; pages: number } = $props();
	const href = (n: number) => (n <= 1 ? path : `${path}?page=${n}`);
</script>

{#if pages > 1}
	<nav class="pager" aria-label="Pagination">
		{#if page > 1}<a class="btn ghost" href={href(page - 1)} rel="prev">Previous</a>{/if}
		<ol>
			{#each Array.from({ length: pages }, (_, i) => i + 1) as n (n)}
				<li><a class="num" class:on={n === page} href={href(n)} aria-current={n === page ? 'page' : undefined}>{n}</a></li>
			{/each}
		</ol>
		{#if page < pages}<a class="btn ghost" href={href(page + 1)} rel="next">Next</a>{/if}
	</nav>
{/if}

<style>
	.pager {
		display: flex;
		align-items: center;
		justify-content: center;
		flex-wrap: wrap;
		gap: 16px;
		margin-top: 64px;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		gap: 4px;
	}
	.num {
		display: grid;
		place-items: center;
		min-width: 40px;
		height: 40px;
		border: 1px solid transparent;
		font-size: 14px;
	}
	.num:hover {
		border-color: var(--grey-3);
	}
	.num.on {
		border-color: var(--ink);
		font-weight: 600;
	}
</style>
