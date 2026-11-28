<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import Breadcrumbs from '$lib/components/Breadcrumbs.svelte';
	import PostCard from '$lib/components/PostCard.svelte';
	import Pager from '$lib/components/Pager.svelte';
	import { SITE, abs } from '$lib/site';
	import { collectionLd, crumbsLd, tagPath } from '$lib/journal';

	let { data } = $props();
	const path = $derived(tagPath(data.tag));
	const canonical = $derived(data.page > 1 ? `${path}?page=${data.page}` : path);
	const crumbs = $derived([
		{ name: SITE.name, href: '/' },
		{ name: 'Journal', href: '/journal' },
		{ name: 'Archive', href: '/journal/archive' },
		{ name: data.tag, href: path }
	]);
	const n = $derived(data.posts.total);
	const description = $derived(`${n} Southstar Journal ${n === 1 ? 'post' : 'posts'} about ${data.tag}: field notes, skills and gear guides from life on the water.`);
	const jsonld = $derived([
		collectionLd({ name: `${data.tag} — Southstar Journal`, description, path: canonical, slugs: data.posts.items.map((p) => p.slug) }, abs, SITE.name),
		crumbsLd(crumbs, abs)
	]);
	const title = $derived(`Journal: ${data.tag}${data.page > 1 ? ` (Page ${data.page})` : ''}`);
</script>

<Seo {title} {description} {canonical} {jsonld} />
<svelte:head>
	{#if data.page > 1}<link rel="prev" href={abs(data.page === 2 ? path : `${path}?page=${data.page - 1}`)} />{/if}
	{#if data.page < data.pages}<link rel="next" href={abs(`${path}?page=${data.page + 1}`)} />{/if}
</svelte:head>

<Breadcrumbs items={crumbs} />
<PageHead kicker="Journal Topic" title={data.tag}>
	<p class="sum label">{n} {n === 1 ? 'Post' : 'Posts'}{data.pages > 1 ? ` · Page ${data.page} of ${data.pages}` : ''}</p>
</PageHead>

<div class="wrap body">
	<ul class="list">
		{#each data.posts.items as p (p.slug)}<li><PostCard post={p} /></li>{/each}
	</ul>
	<Pager {path} page={data.page} pages={data.pages} />

	<nav class="others" aria-labelledby="ot">
		<h2 id="ot" class="label">More Topics</h2>
		<ul>
			{#each data.others as t (t.tag)}<li><a href={tagPath(t.tag)}>{t.tag} <span class="num">{t.count}</span></a></li>{/each}
			<li><a class="all" href="/journal/archive">Full Archive →</a></li>
		</ul>
	</nav>
</div>

<style>
	.sum {
		margin-top: 24px;
	}
	.body {
		border-top: var(--rule-ink);
		padding-top: 48px;
		padding-bottom: clamp(56px, 9vw, 128px);
	}
	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 48px 24px;
	}
	.others {
		margin-top: 80px;
		padding-top: 24px;
		border-top: var(--rule);
	}
	.others h2 {
		margin-bottom: 16px;
	}
	.others ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}
	.others a {
		display: inline-flex;
		gap: 8px;
		padding: 8px 12px;
		border: 1px solid var(--grey-3);
		font-size: 14px;
		font-weight: 500;
		transition: border-color var(--dur-fast) var(--ease);
	}
	.others a:hover {
		border-color: var(--ink);
	}
	.others .num {
		color: var(--grey-2);
		font-weight: 400;
	}
	.others .all {
		border-color: var(--ink);
	}
	@media (max-width: 900px) {
		.list {
			grid-template-columns: 1fr;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.others a {
			transition: none;
		}
	}
</style>
