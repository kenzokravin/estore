<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import PostCard from '$lib/components/PostCard.svelte';

	let { data } = $props();
	const [lead, ...rest] = $derived(data.posts.items);
</script>

<Seo title="Journal" description="Field notes, stories and gear guides from the Southstar crew." canonical="/journal" />
<svelte:head>
	<link rel="alternate" type="application/rss+xml" title="Southstar Journal" href="/journal/rss.xml" />
</svelte:head>

<PageHead kicker="Journal" title="Field Notes" lede="Stories, skills and gear notes from life on the water.">
	<p class="arch-link"><a class="label" href="/journal/archive">Browse The Archive <span aria-hidden="true">→</span></a></p>
</PageHead>

<div class="wrap">
	{#if lead}
		<div class="lead"><PostCard post={lead} large /></div>
	{/if}
	<ul class="list">
		{#each rest as p (p.slug)}<li><PostCard post={p} /></li>{/each}
	</ul>
	{#if !data.posts.items.length}<p class="empty">No posts yet.</p>{/if}
	<p class="more"><a class="btn ghost" href="/journal/archive">Journal Archive</a></p>
</div>

<style>
	.lead {
		padding-bottom: 48px;
		margin-bottom: 48px;
		border-bottom: var(--rule);
	}
	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 48px 24px;
	}
	.empty {
		color: var(--grey-2);
	}
	.arch-link {
		margin: 24px 0 0;
	}
	.arch-link a {
		color: var(--ink);
		border-bottom: 1px solid var(--ink);
		padding-bottom: 2px;
	}
	.more {
		margin: 64px 0 0;
		padding-bottom: clamp(56px, 9vw, 128px);
		text-align: center;
	}
	@media (max-width: 900px) {
		.list {
			grid-template-columns: 1fr;
		}
	}
</style>
