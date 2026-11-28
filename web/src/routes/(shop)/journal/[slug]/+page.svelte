<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PostCard from '$lib/components/PostCard.svelte';
	import NewsletterForm from '$lib/components/NewsletterForm.svelte';
	import { SITE, abs } from '$lib/site';
	import { monthLabel, monthPath, sydneyYM, tagPath } from '$lib/journal';

	let { data } = $props();
	const p = $derived(data.post);
	const ym = $derived(sydneyYM(p.published_at));
	const date = $derived(new Date(p.published_at).toLocaleDateString('en-AU', { day: 'numeric', month: 'long', year: 'numeric' }));

	const jsonld = $derived([
		{
			'@context': 'https://schema.org',
			'@type': 'BlogPosting',
			headline: p.title,
			description: p.seo.description || p.excerpt,
			image: p.cover ? [abs(p.cover.url)] : undefined,
			datePublished: p.published_at,
			author: { '@type': 'Organization', name: p.author || SITE.name },
			publisher: { '@type': 'Organization', name: SITE.name, logo: { '@type': 'ImageObject', url: abs('/favicon.svg') } },
			mainEntityOfPage: abs(`/journal/${p.slug}`),
			keywords: p.tags.join(', ')
		},
		{
			'@context': 'https://schema.org',
			'@type': 'BreadcrumbList',
			itemListElement: [
				{ '@type': 'ListItem', position: 1, name: SITE.name, item: SITE.url },
				{ '@type': 'ListItem', position: 2, name: 'Journal', item: abs('/journal') },
				{ '@type': 'ListItem', position: 3, name: p.title, item: abs(`/journal/${p.slug}`) }
			]
		}
	]);
</script>

<Seo title={p.seo.title || p.title} description={p.seo.description || p.excerpt} image={p.seo.og_image ?? p.cover?.url} type="article" canonical="/journal/{p.slug}" {jsonld} />

<article>
	<header class="wrap head">
		{#if p.archived}
			<p class="archived" role="note">
				<span class="label">Archived</span>
				<span>This post is archived — some details may be out of date. <a href={monthPath(ym.year, ym.month)}>More from {monthLabel(ym.year, ym.month)}</a></span>
			</p>
		{/if}
		<p class="label"><a href="/journal">Journal</a> · <a href={monthPath(ym.year, ym.month)}><time datetime={p.published_at}>{date}</time></a> · {p.author}</p>
		<h1>{p.title}</h1>
		<p class="ex">{p.excerpt}</p>
	</header>
	{#if p.cover}
		<figure class="cover">
			<img src={p.cover.url} alt={p.cover.alt} width={p.cover.width} height={p.cover.height} fetchpriority="high" />
		</figure>
	{/if}
	<div class="wrap body">
		<div class="prose">{@html p.body_html}</div>
		{#if p.tags.length}
			<ul class="tags">
				{#each p.tags as t (t)}<li><a class="label" href={tagPath(t)}>#{t}</a></li>{/each}
			</ul>
		{/if}
		<aside class="nl">
			<h2>Get The Journal</h2>
			<p>New field notes straight to your inbox. Plus 10% off your first order.</p>
			<NewsletterForm source="journal" />
		</aside>
	</div>
</article>

{#if data.more.length}
	<section class="section wrap" aria-labelledby="more">
		<h2 id="more" class="more-title">Keep Reading</h2>
		<ul class="more">
			{#each data.more as m (m.slug)}<li><PostCard post={m} /></li>{/each}
		</ul>
	</section>
{/if}

<style>
	.head {
		max-width: 1000px;
		padding-top: clamp(48px, 8vw, 112px);
		padding-bottom: 40px;
	}
	.head .label {
		margin-bottom: 20px;
	}
	.archived {
		display: flex;
		align-items: baseline;
		gap: 16px;
		margin: 0 0 32px;
		padding: 14px 16px;
		background: var(--grey-1);
		border-left: 2px solid var(--ink);
		font-size: 14px;
	}
	.archived .label {
		margin: 0;
		color: var(--ink);
		flex: none;
	}
	.archived a {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.head h1 {
		font-size: clamp(40px, 6.5vw, 96px);
	}
	.ex {
		font-size: 20px;
		color: var(--grey-2);
		margin: 24px 0 0;
		max-width: 52ch;
	}
	.cover {
		margin: 0 0 clamp(40px, 6vw, 80px);
	}
	.cover img {
		width: 100%;
		max-height: 80vh;
		object-fit: cover;
	}
	.body {
		max-width: 820px;
	}
	.tags {
		list-style: none;
		padding: 0;
		margin: 48px 0 0;
		display: flex;
		flex-wrap: wrap;
		gap: 16px;
	}
	.nl {
		margin-top: 64px;
		padding: 32px;
		background: var(--grey-1);
	}
	.nl h2 {
		font-size: 28px;
		margin-bottom: 8px;
	}
	.nl p {
		color: var(--grey-2);
	}
	.more-title {
		padding-bottom: 20px;
		margin-bottom: 32px;
		border-bottom: var(--rule-ink);
	}
	.more {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 24px;
	}
	@media (max-width: 700px) {
		.more {
			grid-template-columns: 1fr;
		}
	}
</style>
