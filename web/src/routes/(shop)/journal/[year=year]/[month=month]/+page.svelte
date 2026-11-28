<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import Breadcrumbs from '$lib/components/Breadcrumbs.svelte';
	import PostCard from '$lib/components/PostCard.svelte';
	import Pager from '$lib/components/Pager.svelte';
	import { SITE, abs } from '$lib/site';
	import { collectionLd, crumbsLd, monthLabel, monthPath } from '$lib/journal';

	let { data } = $props();
	const label = $derived(monthLabel(data.year, data.month));
	const path = $derived(monthPath(data.year, data.month));
	const canonical = $derived(data.page > 1 ? `${path}?page=${data.page}` : path);
	const crumbs = $derived([
		{ name: SITE.name, href: '/' },
		{ name: 'Journal', href: '/journal' },
		{ name: 'Archive', href: '/journal/archive' },
		{ name: label, href: path }
	]);
	const n = $derived(data.posts.total);
	const description = $derived(`${n} Southstar Journal ${n === 1 ? 'post' : 'posts'} from ${label}: field notes, skills and gear guides from life on the water.`);
	const jsonld = $derived([
		collectionLd({ name: `${label} — Southstar Journal`, description, path: canonical, slugs: data.posts.items.map((p) => p.slug) }, abs, SITE.name),
		crumbsLd(crumbs, abs)
	]);
	const title = $derived(`Journal: ${label}${data.page > 1 ? ` (Page ${data.page})` : ''}`);
</script>

<Seo {title} {description} {canonical} {jsonld} />
<svelte:head>
	{#if data.page > 1}<link rel="prev" href={abs(data.page === 2 ? path : `${path}?page=${data.page - 1}`)} />{/if}
	{#if data.page < data.pages}<link rel="next" href={abs(`${path}?page=${data.page + 1}`)} />{/if}
</svelte:head>

<Breadcrumbs items={crumbs} />
<PageHead kicker="Journal Archive" title={label}>
	<p class="sum label">{n} {n === 1 ? 'Post' : 'Posts'}{data.pages > 1 ? ` · Page ${data.page} of ${data.pages}` : ''}</p>
</PageHead>

<div class="wrap body">
	<ul class="list">
		{#each data.posts.items as p (p.slug)}<li><PostCard post={p} /></li>{/each}
	</ul>
	<Pager {path} page={data.page} pages={data.pages} />

	<nav class="months" aria-label="Other Months">
		{#if data.older}
			<a class="prev" href={monthPath(data.older.year, data.older.month)}>
				<span class="label">← Older</span><span class="m">{monthLabel(data.older.year, data.older.month)}</span>
			</a>
		{:else}<span></span>{/if}
		<a class="label mid" href="/journal/archive">All Months</a>
		{#if data.newer}
			<a class="next" href={monthPath(data.newer.year, data.newer.month)}>
				<span class="label">Newer →</span><span class="m">{monthLabel(data.newer.year, data.newer.month)}</span>
			</a>
		{:else}<span></span>{/if}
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
	.months {
		display: grid;
		grid-template-columns: 1fr auto 1fr;
		align-items: center;
		gap: 24px;
		margin-top: 80px;
		padding-top: 24px;
		border-top: var(--rule);
	}
	.months a {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.next {
		text-align: right;
		align-items: flex-end;
	}
	.m {
		font-family: var(--font-head);
		font-weight: 600;
		font-size: clamp(18px, 2vw, 24px);
		text-transform: uppercase;
		letter-spacing: -0.01em;
		transition: color var(--dur-fast) var(--ease);
	}
	.months a:hover .m {
		color: var(--grey-2);
	}
	.mid {
		color: var(--ink);
	}
	@media (max-width: 900px) {
		.list {
			grid-template-columns: 1fr;
		}
	}
	@media (max-width: 600px) {
		.months {
			grid-template-columns: 1fr 1fr;
		}
		.mid {
			grid-column: 1 / -1;
			grid-row: 2;
			text-align: center;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.m {
			transition: none;
		}
	}
</style>
