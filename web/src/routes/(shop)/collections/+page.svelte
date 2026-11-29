<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import Icon from '$lib/components/Icon.svelte';

	let { data } = $props();
</script>

<Seo title="Collections" description="Shop Southstar by collection: fishing, sailing, swim and gear." />

<PageHead wide kicker="Shop" title="Collections" />

<ul class="wrap wide cols">
	{#each data.collections as c, i (c.slug)}
		<li>
			<a href="/collections/{c.slug}" class="col">
				<div class="media">
					{#if c.hero}<img src={c.hero.url} alt={c.hero.alt} width={c.hero.width} height={c.hero.height} loading={i < 2 ? 'eager' : 'lazy'} />{/if}
				</div>
				<div class="meta">
					<span class="label">{String(i + 1).padStart(2, '0')}</span>
					<h2>{c.title}</h2>
					<Icon name="arrow" />
				</div>
			</a>
		</li>
	{/each}
</ul>

<style>
	.cols {
		list-style: none;
		/* block margins only: `margin: 0` here used to cancel .wrap's auto inline margins (grid stuck left) */
		margin-block: 0;
		padding-bottom: clamp(48px, 6vw, 96px);
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 32px 16px;
	}
	@media (min-width: 1800px) {
		.cols {
			grid-template-columns: repeat(4, minmax(0, 1fr));
		}
	}
	@media (max-width: 1023px) {
		.cols {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
	.media {
		aspect-ratio: 4 / 3;
		overflow: hidden;
		background: var(--grey-1);
	}
	img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.meta {
		display: flex;
		align-items: center;
		gap: 16px;
		padding: 16px 0;
		border-bottom: var(--rule);
	}
	.meta h2 {
		flex: 1;
		font-size: clamp(22px, 2.2vw, 34px);
	}
	.meta :global(svg) {
		transition: transform var(--dur) var(--ease);
	}
	.col:hover .meta :global(svg) {
		transform: translateX(4px);
	}
	@media (max-width: 700px) {
		.cols {
			grid-template-columns: 1fr;
		}
	}
</style>
