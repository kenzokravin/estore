<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import Breadcrumbs from '$lib/components/Breadcrumbs.svelte';
	import PostRows from '$lib/components/PostRows.svelte';
	import { SITE, abs } from '$lib/site';
	import { MONTHS, crumbsLd, monthLabel, monthPath, tagPath } from '$lib/journal';

	let { data } = $props();
	const crumbs = [
		{ name: SITE.name, href: '/' },
		{ name: 'Journal', href: '/journal' },
		{ name: 'Archive', href: '/journal/archive' }
	];
	const description = 'Every Southstar Journal post by month and topic: field notes, skills and gear guides from life on the water.';
	const jsonld = $derived([
		{
			'@context': 'https://schema.org',
			'@type': 'CollectionPage',
			name: 'Journal Archive',
			description,
			url: abs('/journal/archive'),
			isPartOf: { '@type': 'Blog', name: `${SITE.name} Journal`, url: abs('/journal') },
			hasPart: data.archive.years.flatMap((y) =>
				y.months.map((m) => ({ '@type': 'CollectionPage', name: `${monthLabel(y.year, m.month)} — Journal`, url: abs(monthPath(y.year, m.month)) }))
			)
		},
		crumbsLd(crumbs, abs)
	]);
	const max = $derived(Math.max(1, ...data.archive.tags.map((t) => t.count)));
	const plural = (n: number) => `${n} ${n === 1 ? 'Post' : 'Posts'}`;
</script>

<Seo title="Journal Archive" {description} canonical="/journal/archive" {jsonld} />

<Breadcrumbs items={crumbs} />
<PageHead kicker="Journal" title="Archive" lede="Every field note we’ve published, by month and by topic.">
	<p class="sum label">{plural(data.total)} · {data.archive.years.length} {data.archive.years.length === 1 ? 'Year' : 'Years'} · {data.archive.tags.length} Topics</p>
</PageHead>

<div class="wrap grid">
	<aside class="side" aria-label="Archive index">
		<section>
			<h2 class="label">By Year</h2>
			<ul class="years">
				{#each data.archive.years as y (y.year)}
					<li><a href="#y{y.year}"><span>{y.year}</span><span class="num n">{y.count}</span></a></li>
				{/each}
			</ul>
		</section>
		<section>
			<h2 class="label">Topics</h2>
			<ul class="tags">
				{#each data.archive.tags as t (t.tag)}
					<li>
						<a href={tagPath(t.tag)} style="--w:{Math.round((t.count / max) * 100)}%">
							<span>{t.tag}</span><span class="num n">{t.count}</span>
						</a>
					</li>
				{/each}
			</ul>
		</section>
	</aside>

	<div class="main">
		{#each data.archive.years as y (y.year)}
			<section class="year" id="y{y.year}" aria-labelledby="h{y.year}">
				<header class="yh">
					<h2 id="h{y.year}">{y.year}</h2>
					<p class="label">{plural(y.count)}</p>
				</header>
				{#each y.months as m (m.month)}
					{@const list = data.byMonth[`${y.year}-${m.month}`] ?? []}
					<article class="month">
						<header class="mh">
							<h3><a href={monthPath(y.year, m.month)}>{MONTHS[m.month - 1]}</a></h3>
							<a class="label all" href={monthPath(y.year, m.month)}>
								{list.length < m.count ? `View All ${m.count}` : plural(m.count)} <span aria-hidden="true">→</span>
							</a>
						</header>
						{#if list.length}<PostRows posts={list} />{/if}
					</article>
				{/each}
			</section>
		{:else}
			<p class="empty">No posts yet.</p>
		{/each}
	</div>
</div>

<style>
	.sum {
		margin-top: 24px;
	}
	.grid {
		display: grid;
		grid-template-columns: 260px minmax(0, 1fr);
		gap: clamp(32px, 6vw, 96px);
		padding-bottom: clamp(56px, 9vw, 128px);
		border-top: var(--rule-ink);
		padding-top: 32px;
	}
	.side {
		position: sticky;
		top: calc(var(--header-h) + 24px);
		align-self: start;
		display: grid;
		gap: 40px;
	}
	.side h2 {
		margin-bottom: 12px;
	}
	.side ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.side a {
		position: relative;
		display: flex;
		justify-content: space-between;
		gap: 12px;
		padding: 8px 0;
		border-bottom: var(--rule);
		font-size: 14px;
		font-weight: 500;
	}
	.years a {
		font-size: 18px;
		font-weight: 600;
	}
	/* Hard-edged weight bar under each topic: wider = more posts. */
	.tags a::after {
		content: '';
		position: absolute;
		left: 0;
		bottom: -1px;
		height: 2px;
		width: var(--w);
		background: var(--ink);
		transform-origin: left;
		transition: transform var(--dur) var(--ease);
	}
	.tags a:hover::after {
		transform: scaleX(1.04);
	}
	.n {
		color: var(--grey-2);
		font-weight: 400;
	}
	.side a:hover span:first-child,
	.mh a:hover {
		color: var(--grey-2);
	}
	.year + .year {
		margin-top: 72px;
	}
	.yh {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 16px;
		padding-bottom: 16px;
		border-bottom: var(--rule-ink);
		scroll-margin-top: calc(var(--header-h) + 24px);
	}
	.yh h2 {
		font-size: clamp(48px, 7vw, 96px);
		line-height: 0.9;
	}
	.month {
		display: grid;
		grid-template-columns: 200px minmax(0, 1fr);
		gap: 24px;
		padding: 24px 0;
		border-bottom: var(--rule);
	}
	.mh {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.mh h3 {
		font-size: 22px;
	}
	.all {
		color: var(--ink);
	}
	.month :global(.rows a) {
		padding-top: 4px;
	}
	.month :global(.rows li + li a) {
		padding-top: 12px;
	}
	.empty {
		color: var(--grey-2);
	}
	@media (max-width: 900px) {
		.grid {
			grid-template-columns: 1fr;
		}
		.side {
			position: static;
			grid-template-columns: 1fr;
			gap: 28px;
		}
		.years {
			display: flex;
			flex-wrap: wrap;
			gap: 0 24px;
		}
		.years a {
			border: 0;
			gap: 8px;
		}
		.tags {
			display: flex;
			flex-wrap: wrap;
			gap: 8px;
		}
		.tags a {
			border: 1px solid var(--grey-3);
			padding: 6px 10px;
			gap: 8px;
		}
		.tags a::after {
			display: none;
		}
		.month {
			grid-template-columns: 1fr;
			gap: 8px;
		}
		.mh {
			flex-direction: row;
			justify-content: space-between;
			align-items: baseline;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.tags a::after {
			transition: none;
		}
	}
</style>
