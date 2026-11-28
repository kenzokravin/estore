<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import Logo from '$lib/components/Logo.svelte';
	import Star from '$lib/components/Star.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import ProductGrid from '$lib/components/ProductGrid.svelte';
	import PostCard from '$lib/components/PostCard.svelte';
	import NewsletterForm from '$lib/components/NewsletterForm.svelte';
	import { SITE, abs } from '$lib/site';

	let { data } = $props();

	const jsonld = $derived([
		{
			'@context': 'https://schema.org',
			'@type': 'Organization',
			name: SITE.name,
			url: SITE.url,
			logo: abs('/favicon.svg'),
			sameAs: Object.values(data.settings.socials).filter((u) => u.startsWith('http'))
		},
		{
			'@context': 'https://schema.org',
			'@type': 'WebSite',
			name: SITE.name,
			url: SITE.url,
			potentialAction: {
				'@type': 'SearchAction',
				target: `${SITE.url}/shop?q={search_term_string}`,
				'query-input': 'required name=search_term_string'
			}
		}
	]);
</script>

<Seo {jsonld} canonical="/" />

<section class="hero" aria-labelledby="hero-title">
	<img
		class="hero-img"
		src="/placeholders/placeholder3.jpg"
		alt="Angler with arms outstretched on a boat over calm blue water"
		width="3008"
		height="2008"
		fetchpriority="high"
		decoding="async"
	/>
	<div class="hero-shade" aria-hidden="true"></div>
	<div class="hero-inner wrap">
		<p class="label hero-kicker"><span class="star"><Star /></span> SS/26 — Offshore Collection</p>
		<h1 id="hero-title"><span class="visually-hidden">Southstar — </span>Built For The Salt</h1>
		<div class="hero-cta">
			<a class="btn light" href="/shop">Shop Now <Icon name="arrow" size={16} /></a>
			<a class="btn ghost-light" href="/collections/fishing">Fishing</a>
		</div>
	</div>
	<div class="hero-mark wrap" aria-hidden="true"><Logo /></div>
</section>

<section class="section wrap" aria-labelledby="featured-title">
	<header class="sec-head">
		<div>
			<p class="label">01 — Featured</p>
			<h2 id="featured-title">Southstar Picks</h2>
		</div>
		<a class="more" href="/shop">View All <Icon name="arrow" size={16} /></a>
	</header>
	<ProductGrid products={data.featured} />
</section>

<section class="split" aria-labelledby="split-title">
	<div class="split-img">
		<img src="/placeholders/placeholder1.jpg" alt="Two people relaxing on the deck of a yacht" width="800" height="533" loading="lazy" />
	</div>
	<div class="split-body">
		<p class="label">02 — Collection</p>
		<h2 id="split-title">Coastal Essentials</h2>
		<p>Clean, quiet pieces for days on deck and nights at the marina. Organic cotton, recycled fabrics, nothing you don't need.</p>
		<a class="btn" href="/collections/sailing">Shop Sailing</a>
	</div>
</section>

{#if data.posts.length}
	<section class="section wrap" aria-labelledby="journal-title">
		<header class="sec-head">
			<div>
				<p class="label">03 — Journal</p>
				<h2 id="journal-title">Field Notes</h2>
			</div>
			<a class="more" href="/journal">Read The Journal <Icon name="arrow" size={16} /></a>
		</header>
		<ul class="posts">
			{#each data.posts as p (p.slug)}<li><PostCard post={p} /></li>{/each}
		</ul>
	</section>
{/if}

<section class="ops" aria-labelledby="ops-title">
	<div class="wrap ops-inner">
		<p class="label">04 — Commercial</p>
		<h2 id="ops-title">Running A Charter?</h2>
		<p>Contract pricing, bulk ordering and invoice terms for charter, tour and marine operators.</p>
		<a class="btn light" href="/operators">Commercial Accounts <Icon name="arrow" size={16} /></a>
	</div>
</section>

<section class="section wrap community" aria-labelledby="community-title">
	<div class="community-star" aria-hidden="true"><Star /></div>
	<p class="label">05 — Community</p>
	<h2 id="community-title">Join The Crew</h2>
	<p class="lede">Field notes, early access and 10% off your first order.</p>
	<div class="community-form"><NewsletterForm source="home" /></div>
</section>

<style>
	.hero {
		position: relative;
		height: 100svh;
		min-height: 560px;
		color: var(--white);
		overflow: hidden;
		background: #1d3c55;
	}
	.hero-img {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: 50% 40%;
	}
	.hero-shade {
		position: absolute;
		inset: 0;
		background:
			linear-gradient(180deg, rgb(10 10 10 / 0.35) 0%, transparent 22%),
			linear-gradient(0deg, rgb(10 10 10 / 0.55) 0%, transparent 55%);
	}
	.hero-inner {
		position: absolute;
		left: 0;
		right: 0;
		bottom: clamp(120px, 22vh, 220px);
	}
	.hero-kicker {
		color: rgb(255 255 255 / 0.85);
		margin-bottom: 18px;
	}
	.star {
		color: var(--accent);
	}
	.hero h1 {
		max-width: 10ch;
		font-size: clamp(48px, 9vw, 148px);
		line-height: 0.88;
	}
	.hero-cta {
		display: flex;
		gap: 10px;
		margin-top: 32px;
		flex-wrap: wrap;
	}
	:global(.btn.ghost-light) {
		background: transparent;
		color: var(--white);
		border-color: rgb(255 255 255 / 0.7);
	}
	:global(.btn.ghost-light:hover) {
		background: var(--white);
		color: var(--ink);
	}
	.hero-mark {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 28px;
		height: clamp(18px, 2.4vw, 32px);
	}

	.sec-head {
		display: flex;
		justify-content: space-between;
		align-items: flex-end;
		gap: 24px;
		margin-bottom: clamp(28px, 4vw, 48px);
		padding-bottom: 20px;
		border-bottom: var(--rule-ink);
	}
	.sec-head .label {
		margin-bottom: 12px;
	}
	.more {
		display: inline-flex;
		gap: 8px;
		align-items: center;
		font-family: var(--font-mono);
		font-size: 12px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		white-space: nowrap;
	}
	.more :global(svg) {
		transition: transform var(--dur) var(--ease);
	}
	.more:hover :global(svg) {
		transform: translateX(4px);
	}

	.split {
		display: grid;
		grid-template-columns: 1.3fr 1fr;
		background: var(--grey-1);
	}
	.split-img img {
		width: 100%;
		height: 100%;
		min-height: 420px;
		object-fit: cover;
	}
	.split-body {
		padding: clamp(40px, 6vw, 96px);
		align-self: center;
		max-width: 560px;
	}
	.split-body h2 {
		margin: 14px 0 20px;
	}
	.split-body p:not(.label) {
		color: #3a3a38;
		margin-bottom: 28px;
	}

	.posts {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 24px;
	}

	.ops {
		background: var(--ink);
		color: var(--white);
	}
	.ops-inner {
		padding-block: clamp(64px, 9vw, 120px);
		display: grid;
		gap: 18px;
		justify-items: start;
	}
	.ops-inner p:not(.label) {
		color: rgb(255 255 255 / 0.7);
		max-width: 48ch;
		margin: 0 0 12px;
	}
	.ops h2 {
		font-size: clamp(36px, 6vw, 88px);
	}

	.community {
		text-align: center;
		display: grid;
		justify-items: center;
	}
	.community-star {
		color: var(--accent);
		font-size: 28px;
		margin-bottom: 20px;
	}
	.community h2 {
		margin: 12px 0;
	}
	.community .lede {
		color: var(--grey-2);
	}
	.community-form {
		width: min(480px, 100%);
		margin-top: 16px;
		text-align: left;
	}

	@media (max-width: 900px) {
		.split {
			grid-template-columns: 1fr;
		}
		.posts {
			grid-template-columns: 1fr;
			gap: 40px;
		}
		.sec-head {
			flex-direction: column;
			align-items: flex-start;
		}
	}
</style>
