<script lang="ts">
	import { page } from '$app/state';
	import type { ShopCategory } from '$lib/types';
	import { withParam } from '$lib/filters';

	// Shop All tiles (PLAN 62). A tile filters Shop All to its collection; the active tile clears it.
	let { categories, active = [] }: { categories: ShopCategory[]; active?: string[] } = $props();
	const on = (slug: string) => active.length === 1 && active[0] === slug;
</script>

<nav class="strip wrap wide" aria-label="Shop by category">
	<ul>
		{#each categories as c, i (c.slug)}
			<li>
				<a href={withParam(page.url, 'collection', on(c.slug) ? null : c.slug)} class:on={on(c.slug)} aria-current={on(c.slug) ? 'true' : undefined}>
					<span class="media">
						{#if c.image}
							<img
								src={c.image.url}
								srcset={c.image.srcset ?? undefined}
								sizes="(min-width: 1024px) 12vw, 36vw"
								alt=""
								width={c.image.width}
								height={c.image.height}
								loading={i < 6 ? 'eager' : 'lazy'}
								decoding="async"
							/>
						{/if}
					</span>
					<span class="name">{c.label}</span>
				</a>
			</li>
		{/each}
	</ul>
</nav>

<style>
	.strip {
		margin-bottom: clamp(24px, 3vw, 40px);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0 0 4px;
		display: grid;
		grid-auto-flow: column;
		grid-auto-columns: minmax(132px, 240px); /* refined tiles; a few categories don't blow up to full width */
		gap: 12px;
		overflow-x: auto;
		scroll-snap-type: x mandatory;
		scrollbar-width: none;
	}
	ul::-webkit-scrollbar {
		display: none;
	}
	li {
		scroll-snap-align: start;
		min-width: 0;
	}
	a {
		display: grid;
		gap: 10px;
	}
	.media {
		position: relative;
		display: block;
		aspect-ratio: 4 / 5;
		overflow: hidden;
		background: var(--grey-1);
	}
	img {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		transition: transform var(--dur-slow) var(--ease);
	}
	.media::after {
		content: '';
		position: absolute;
		inset: 0;
		box-shadow: inset 0 0 0 0 var(--ink);
		transition: box-shadow var(--dur-fast) var(--ease);
	}
	a.on .media::after {
		box-shadow: inset 0 0 0 2px var(--ink);
	}
	@media (hover: hover) {
		a:hover img {
			transform: scale(1.03);
		}
	}
	.name {
		font-family: var(--font-body);
		font-size: 12px;
		font-weight: 600;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		text-underline-offset: 4px;
	}
	a.on .name,
	a:hover .name {
		text-decoration: underline;
	}
	a:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	@media (prefers-reduced-motion: reduce) {
		img {
			transition: none;
		}
	}
	@media (max-width: 600px) {
		ul {
			grid-auto-columns: 36%;
			gap: 8px;
		}
	}
</style>
