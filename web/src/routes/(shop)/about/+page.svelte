<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import Star from '$lib/components/Star.svelte';
	import Icon from '$lib/components/Icon.svelte';

	let { data } = $props();
	const page = $derived(data.page);

	const values = [
		['01', 'Tested On Water', 'Every piece is worn by skippers, anglers and sailors before it reaches you.'],
		['02', 'Recycled First', 'Recycled polyester and nylon wherever performance allows. Organic cotton where it doesn’t.'],
		['03', 'Built To Last', 'Reinforced seams, salt-resistant hardware and fabrics that hold their colour.']
	];
</script>

<Seo title="About" description={page?.seo.description ?? 'Southstar makes clothing and gear for people who live by the water.'} image="/placeholders/placeholder1.jpg" />

<section class="intro wrap">
	<p class="label"><span class="acc"><Star /></span> About</p>
	<h1>Steer By<br />The Southern Cross</h1>
</section>

<figure class="banner">
	<img src="/placeholders/placeholder2.jpg" alt="Sailor standing at the bow beneath a white sail" width="800" height="600" fetchpriority="high" />
</figure>

<section class="wrap story">
	<div class="prose">{@html page?.body_html ?? ''}</div>
</section>

<section class="wrap values" aria-label="What we stand for">
	{#each values as [n, t, d] (n)}
		<div class="val">
			<span class="label">{n}</span>
			<h2>{t}</h2>
			<p>{d}</p>
		</div>
	{/each}
</section>

<section class="wrap cta">
	<a class="btn" href="/shop">Shop The Collection <Icon name="arrow" size={16} /></a>
	<a class="btn ghost" href="/contact">Get In Touch</a>
</section>

<style>
	.intro {
		padding-block: clamp(48px, 8vw, 112px) clamp(32px, 5vw, 64px);
	}
	.intro .label {
		margin-bottom: 20px;
	}
	.acc {
		color: var(--accent);
	}
	.intro h1 {
		font-size: clamp(44px, 9vw, 140px);
	}
	.banner {
		margin: 0;
	}
	.banner img {
		width: 100%;
		height: clamp(320px, 60vh, 720px);
		object-fit: cover;
	}
	.story {
		display: grid;
		grid-template-columns: 1fr 2fr;
		padding-block: clamp(48px, 8vw, 112px);
	}
	.story .prose {
		grid-column: 2;
	}
	.values {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		border-top: var(--rule-ink);
	}
	.val {
		padding: 32px 24px 40px 0;
		border-right: var(--rule);
	}
	.val + .val {
		padding-left: 24px;
	}
	.val:last-child {
		border-right: 0;
	}
	.val h2 {
		font-size: clamp(24px, 2.4vw, 32px);
		margin: 16px 0 12px;
	}
	.val p {
		color: var(--grey-2);
	}
	.cta {
		display: flex;
		gap: 10px;
		flex-wrap: wrap;
		padding-top: 48px;
	}
	@media (max-width: 900px) {
		.story {
			grid-template-columns: 1fr;
		}
		.story .prose {
			grid-column: 1;
		}
		.values {
			grid-template-columns: 1fr;
		}
		.val,
		.val + .val {
			padding: 28px 0;
			border-right: 0;
			border-bottom: var(--rule);
		}
	}
</style>
