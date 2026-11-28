<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import Icon from '$lib/components/Icon.svelte';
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

	type Tile = { href: string; kicker: string; title: string; cta: string; src: string; w: number; h: number; alt: string; pos: string };
	const P1 = { src: '/placeholders/placeholder1.jpg', w: 800, h: 533 };
	const P2 = { src: '/placeholders/placeholder2.jpg', w: 800, h: 600 };
	const P3 = { src: '/placeholders/placeholder3.jpg', w: 3008, h: 2008 };

	const duo: Tile[] = [
		{ href: '/collections/fishing', kicker: 'Collection', title: 'Fishing', cta: 'Shop Fishing', ...P2, alt: 'Man in a short-sleeve shirt at the bow of a boat', pos: '40% 50%' },
		{ href: '/collections/sailing', kicker: 'Collection', title: 'Sailing', cta: 'Shop Sailing', ...P1, alt: 'Two people relaxing on the deck of a yacht', pos: '62% 50%' }
	];
	const trio: Tile[] = [
		{ href: '/collections/gear', kicker: 'Collection', title: 'Gear', cta: 'Shop Gear', ...P1, alt: 'Man in a white polo seated on a yacht deck', pos: '18% 50%' },
		{ href: '/shop', kicker: 'Everything', title: 'Shop All', cta: 'Browse All', ...P2, alt: 'White sail against a clear sky', pos: '88% 40%' },
		{ href: '/operators', kicker: 'For Operators', title: 'Commercial Accounts', cta: 'Apply Now', ...P3, alt: 'Calm water off the stern of a boat', pos: '92% 55%' }
	];
</script>

<Seo {jsonld} canonical="/" />

<section class="hero" aria-labelledby="hero-title">
	<img
		class="cover"
		src={P3.src}
		alt="Angler with arms outstretched on a boat over calm blue water"
		width={P3.w}
		height={P3.h}
		fetchpriority="high"
		decoding="async"
		style="object-position: 50% 42%"
	/>
	<div class="shade" aria-hidden="true"></div>
	<div class="hero-inner">
		<p class="kicker">SS/26 — Offshore</p>
		<h1 id="hero-title"><span class="visually-hidden">Southstar — </span>Built For<br />The Salt</h1>
		<a class="btn light" href="/shop">Shop Now <Icon name="arrow" size={16} /></a>
	</div>
</section>

<nav class="quick wrap" aria-label="Quick Links">
	<a class="btn" href="/shop">Shop All</a>
	<a class="btn ghost" href="/collections">Collections</a>
	<a class="btn ghost" href="/journal">Journal</a>
	<a class="btn ghost" href="/operators">Commercial Accounts</a>
</nav>

<nav class="blocks" aria-label="Explore">
	<div class="row duo">
		{#each duo as t (t.href)}
			<a class="tile" href={t.href}>
				<img class="cover" src={t.src} alt={t.alt} width={t.w} height={t.h} loading="lazy" decoding="async" style="object-position: {t.pos}" />
				<span class="shade" aria-hidden="true"></span>
				<span class="cap"><span class="kicker">{t.kicker}</span><span class="t">{t.title}</span><span class="btn light cta">{t.cta} <Icon name="arrow" size={14} /></span></span>
			</a>
		{/each}
	</div>

	<a class="tile wide" href="/journal">
		<img class="cover" src={P3.src} alt="Arms outstretched over open water" width={P3.w} height={P3.h} loading="lazy" decoding="async" style="object-position: 50% 80%; scale: 1.5; transform-origin: 78% 70%" />
		<span class="shade" aria-hidden="true"></span>
		<span class="cap">
			<span class="kicker">{data.latest ? `Journal — ${data.latest.title}` : 'Journal'}</span>
			<span class="t">Field Notes</span>
			<span class="btn light cta">Read The Journal <Icon name="arrow" size={14} /></span>
		</span>
	</a>

	<div class="row trio">
		{#each trio as t (t.href)}
			<a class="tile" href={t.href}>
				<img class="cover" src={t.src} alt={t.alt} width={t.w} height={t.h} loading="lazy" decoding="async" style="object-position: {t.pos}" />
				<span class="shade" aria-hidden="true"></span>
				<span class="cap"><span class="kicker">{t.kicker}</span><span class="t">{t.title}</span><span class="btn light cta">{t.cta} <Icon name="arrow" size={14} /></span></span>
			</a>
		{/each}
	</div>
</nav>

<section class="crew" aria-labelledby="crew-title">
	<div class="crew-inner wrap">
		<h2 id="crew-title">Join<br />The Crew</h2>
		<div class="crew-form">
			<p>Field notes, early access to drops and 10% off your first order.</p>
			<NewsletterForm source="home" tone="dark" />
		</div>
	</div>
</section>

<style>
	.cover {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.shade {
		position: absolute;
		inset: 0;
		background: linear-gradient(0deg, rgb(10 10 10 / 0.55) 0%, rgb(10 10 10 / 0.18) 38%, transparent 62%);
		pointer-events: none;
	}
	.kicker {
		display: block;
		font-size: 11px;
		font-weight: 500;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: rgb(255 255 255 / 0.85);
		margin: 0 0 14px;
	}

	/* Hero fills the viewport below the solid header */
	.hero {
		position: relative;
		height: calc(100svh - var(--header-h));
		min-height: 520px;
		max-height: 1100px;
		overflow: hidden;
		color: var(--white);
		background: #1d3c55;
	}
	.hero-inner {
		position: absolute;
		left: var(--gutter);
		right: var(--gutter);
		bottom: clamp(32px, 6vw, 72px);
	}
	.hero .shade {
		background:
			linear-gradient(0deg, rgb(10 10 10 / 0.6) 0%, rgb(10 10 10 / 0.25) 45%, transparent 70%),
			linear-gradient(90deg, rgb(10 10 10 / 0.25) 0%, transparent 55%);
	}
	.hero h1 {
		font-size: clamp(56px, 11vw, 184px);
		line-height: 0.86;
		letter-spacing: -0.035em;
		margin-bottom: clamp(24px, 3vw, 40px);
	}

	/* Hard-edged campaign grid: 1px hairline seams, no radius, no shadow */
	.blocks {
		display: grid;
		gap: 1px;
		background: var(--white);
		border-top: 1px solid var(--white);
	}
	.row {
		display: grid;
		gap: 1px;
	}
	.duo {
		grid-template-columns: repeat(2, minmax(0, 1fr));
	}
	.trio {
		grid-template-columns: repeat(3, minmax(0, 1fr));
	}
	.tile {
		position: relative;
		display: block;
		overflow: hidden;
		background: #1d3c55;
		color: var(--white);
	}
	.duo .tile {
		height: clamp(480px, 58vw, 92svh);
	}
	.trio .tile {
		aspect-ratio: 3 / 4;
	}
	.tile.wide {
		height: clamp(420px, 44vw, 760px);
	}
	.cap {
		position: absolute;
		left: clamp(20px, 3vw, 40px);
		right: clamp(20px, 3vw, 40px);
		bottom: clamp(20px, 3vw, 40px);
	}
	.cap .t {
		display: block;
		font-family: var(--font-head);
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: -0.03em;
		line-height: 0.88;
		font-size: clamp(44px, 6.4vw, 104px);
	}
	.trio .cap .t {
		font-size: clamp(36px, 3.8vw, 64px);
	}
	.wide .cap .t {
		font-size: clamp(52px, 9vw, 152px);
	}
	.cap .kicker {
		margin-bottom: 12px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.cta {
		margin-top: clamp(16px, 2vw, 24px);
		pointer-events: none; /* the whole tile is the link */
	}
	@media (hover: hover) {
		.tile:hover .cta {
			background: transparent;
			color: var(--white);
			border-color: var(--white);
		}
	}
	.quick {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 10px;
		padding-block: clamp(20px, 3vw, 32px);
	}
	.tile:focus-visible {
		outline-offset: -4px;
		outline-color: var(--white);
	}

	/* Community: solid ink block, big type */
	.crew {
		background: var(--ink);
		color: var(--white);
		border-top: 1px solid var(--white);
	}
	.crew-inner {
		display: grid;
		grid-template-columns: 1.3fr 1fr;
		align-items: end;
		gap: clamp(32px, 6vw, 120px);
		padding-block: clamp(72px, 11vw, 168px);
	}
	.crew h2 {
		font-size: clamp(56px, 10vw, 168px);
		line-height: 0.86;
		letter-spacing: -0.035em;
	}
	.crew-form p {
		color: rgb(255 255 255 / 0.7);
		max-width: 36ch;
		margin-bottom: 24px;
	}

	@media (max-width: 900px) {
		.trio {
			grid-template-columns: 1fr 1fr;
		}
		.trio .tile:last-child {
			grid-column: 1 / -1;
			aspect-ratio: 16 / 10;
		}
		.tile.wide {
			height: clamp(420px, 110vw, 640px);
		}
		.crew-inner {
			grid-template-columns: 1fr;
			align-items: start;
		}
	}
	@media (max-width: 600px) {
		.duo,
		.trio {
			grid-template-columns: 1fr;
		}
		.duo .tile,
		.trio .tile,
		.trio .tile:last-child {
			height: auto;
			aspect-ratio: 4 / 5;
		}
	}
</style>
