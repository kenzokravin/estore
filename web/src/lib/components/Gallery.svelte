<script lang="ts">
	import type { Image } from '$lib/types';
	import Icon from './Icon.svelte';

	let {
		images,
		title,
		index = $bindable(0),
		mode = 'page',
		onopen
	}: { images: Image[]; title: string; index?: number; mode?: 'page' | 'lightbox'; onopen?: () => void } = $props();

	const imgs = $derived(images.slice(0, 5));
	const n = $derived(imgs.length);
	const go = (i: number) => (index = (i + n) % n);

	let stage = $state<HTMLDivElement | null>(null);

	// ── hover zoom (desktop mouse only, page mode) ──
	let zoom = $state(false);
	let origin = $state('50% 50%');
	const canHover = () => typeof matchMedia !== 'undefined' && matchMedia('(hover: hover) and (pointer: fine)').matches;

	function onMove(e: PointerEvent) {
		if (drag) return onDrag(e);
		if (mode !== 'page' || e.pointerType !== 'mouse' || !canHover() || !stage) return;
		const r = stage.getBoundingClientRect();
		const x = Math.min(100, Math.max(0, ((e.clientX - r.left) / r.width) * 100));
		const y = Math.min(100, Math.max(0, ((e.clientY - r.top) / r.height) * 100));
		origin = `${x.toFixed(1)}% ${y.toFixed(1)}%`;
		zoom = true;
	}

	// ── swipe (touch / pen) ──
	let drag = $state(false);
	let dx = $state(0);
	let startX = 0;
	let startY = 0;
	let startT = 0;
	let moved = false;

	function onDown(e: PointerEvent) {
		moved = false;
		startX = e.clientX;
		startY = e.clientY;
		startT = performance.now();
		if (e.pointerType === 'mouse' || n < 2) return;
		drag = true;
		dx = 0;
	}
	function onDrag(e: PointerEvent) {
		const x = e.clientX - startX;
		if (Math.abs(e.clientY - startY) > Math.abs(x) && Math.abs(x) < 10) return; // vertical scroll wins
		if (Math.abs(x) > 6) moved = true;
		const edge = (index === 0 && x > 0) || (index === n - 1 && x < 0);
		dx = edge ? x / 3 : x;
	}
	function onUp(e: PointerEvent) {
		if (Math.abs(e.clientX - startX) > 6) moved = true;
		if (drag) {
			const w = stage?.clientWidth ?? 1;
			const fast = Math.abs(dx) / Math.max(1, performance.now() - startT) > 0.4;
			if ((Math.abs(dx) > w * 0.18 || (fast && Math.abs(dx) > 24)) && n > 1) {
				if (dx < 0 && index < n - 1) index += 1;
				else if (dx > 0 && index > 0) index -= 1;
			}
			drag = false;
			dx = 0;
		}
	}
	function onClick() {
		if (moved || mode !== 'page') return;
		onopen?.();
	}

	function onKey(e: KeyboardEvent) {
		if (n < 2) return;
		if (e.key === 'ArrowRight') go(index + 1);
		else if (e.key === 'ArrowLeft') go(index - 1);
		else if (e.key === 'Home') go(0);
		else if (e.key === 'End') go(n - 1);
		else return;
		e.preventDefault();
	}
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<section
	class="gallery {mode}"
	aria-roledescription="carousel"
	aria-label="{title} images"
	tabindex={mode === 'page' ? 0 : -1}
	onkeydown={onKey}
>
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div
		class="stage"
		class:zoom
		bind:this={stage}
		onpointerdown={onDown}
		onpointermove={onMove}
		onpointerup={onUp}
		onpointercancel={() => ((drag = false), (dx = 0))}
		onpointerleave={() => (zoom = false)}
		onclick={onClick}
	>
		<div class="track" class:dragging={drag} style:transform="translate3d(calc({-index * 100}% + {dx}px), 0, 0)">
			{#each imgs as img, i (img.url + i)}
				<div class="slide" role="group" aria-roledescription="slide" aria-label="{i + 1} of {n}" aria-hidden={i !== index}>
					<img
						src={img.url}
						srcset={img.srcset ?? undefined}
						sizes={mode === 'lightbox' ? '100vw' : '(min-width: 1024px) 58vw, 100vw'}
						alt={img.alt}
						width={img.width}
						height={img.height}
						loading={i === 0 ? 'eager' : 'lazy'}
						fetchpriority={i === 0 && mode === 'page' ? 'high' : undefined}
						decoding="async"
						draggable="false"
						style:transform-origin={i === index ? origin : undefined}
					/>
				</div>
			{/each}
		</div>

		{#if n > 1}
			<button type="button" class="nav prev" aria-label="Previous image" onclick={(e) => (e.stopPropagation(), go(index - 1))}>
				<span class="arr l" aria-hidden="true"><Icon name="arrow" size={18} /></span>
			</button>
			<button type="button" class="nav next" aria-label="Next image" onclick={(e) => (e.stopPropagation(), go(index + 1))}>
				<Icon name="arrow" size={18} />
			</button>
			<p class="count label" aria-live="polite">{index + 1} / {n}</p>
		{/if}
		{#if mode === 'page' && onopen}
			<button type="button" class="expand" aria-label="Open fullscreen gallery" onclick={(e) => (e.stopPropagation(), onopen())}>
				<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true"><path d="M2 6V2h4M14 6V2h-4M2 10v4h4M14 10v4h-4" /></svg>
			</button>
		{/if}
	</div>

	{#if n > 1}
		<div class="thumbs" role="group" aria-label="Choose image">
			{#each imgs as img, i (img.url + i)}
				<button type="button" class:on={i === index} aria-label="Show image {i + 1} of {n}" aria-current={i === index ? 'true' : undefined} onclick={() => (index = i)}>
					<img src={img.url} alt="" width="72" height="72" loading="lazy" decoding="async" draggable="false" />
				</button>
			{/each}
		</div>
	{/if}
</section>

<style>
	.gallery {
		display: grid;
		gap: 8px;
		outline-offset: 4px;
	}
	.stage {
		position: relative;
		overflow: hidden;
		background: var(--grey-1);
		aspect-ratio: 1 / 1;
		touch-action: pan-y pinch-zoom;
		user-select: none;
		-webkit-user-select: none;
	}
	.page .stage {
		cursor: zoom-in;
	}
	.track {
		display: flex;
		height: 100%;
		transition: transform var(--dur-slow) var(--ease);
		will-change: transform;
	}
	.track.dragging {
		transition: none;
	}
	.slide {
		flex: 0 0 100%;
		height: 100%;
		overflow: hidden;
	}
	.slide img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		/* Only the scale animates (enter/leave). transform-origin is set inline on every
		   pointermove and deliberately NOT transitioned, so the pan tracks the cursor 1:1. */
		transition-property: transform;
		/* Symmetric ease-in-out so both zoom-in and zoom-out glide (≤ 300ms rule). */
		transition-duration: 280ms;
		transition-timing-function: cubic-bezier(0.45, 0, 0.25, 1);
		/* Constant layer: toggling will-change with the zoom class caused a snap at start/end. */
		will-change: transform;
		backface-visibility: hidden;
		pointer-events: none;
	}
	.stage.zoom .slide img {
		transform: scale(2);
	}
	.stage.zoom .slide[aria-hidden='true'] img {
		transform: none;
	}
	.nav,
	.expand {
		position: absolute;
		z-index: 2;
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		border: 0;
		background: var(--white);
		color: var(--ink);
		cursor: pointer;
		opacity: 0;
		transition:
			opacity var(--dur) var(--ease),
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	.nav {
		top: 50%;
		translate: 0 -50%;
	}
	.prev {
		left: 12px;
	}
	.next {
		right: 12px;
	}
	.arr.l {
		display: grid;
		transform: scaleX(-1);
	}
	.expand {
		top: 12px;
		right: 12px;
	}
	.nav:hover,
	.expand:hover {
		background: var(--ink);
		color: var(--white);
	}
	.stage:hover .nav,
	.stage:hover .expand,
	.nav:focus-visible,
	.expand:focus-visible {
		opacity: 1;
	}
	.stage.zoom .nav,
	.stage.zoom .expand {
		opacity: 0;
		pointer-events: none;
	}
	.count {
		position: absolute;
		z-index: 2;
		left: 12px;
		bottom: 10px;
		margin: 0;
		padding: 3px 7px;
		background: var(--white);
		color: var(--ink);
		font-size: 10px;
	}
	.thumbs {
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 72px));
		gap: 8px;
	}
	.thumbs button {
		padding: 0;
		border: 0;
		background: var(--grey-1);
		aspect-ratio: 1;
		cursor: pointer;
		position: relative;
		opacity: 0.6;
		transition: opacity var(--dur-fast) var(--ease);
	}
	.thumbs button::after {
		content: '';
		position: absolute;
		inset: 0;
		box-shadow: inset 0 0 0 1px transparent;
		transition: box-shadow var(--dur-fast) var(--ease);
	}
	.thumbs button:hover {
		opacity: 1;
	}
	.thumbs button.on {
		opacity: 1;
	}
	.thumbs button.on::after {
		box-shadow: inset 0 0 0 2px var(--ink);
	}
	.thumbs img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	/* Lightbox: fill the viewport, contain the whole image. */
	.lightbox {
		height: 100%;
		grid-template-rows: minmax(0, 1fr) auto;
		padding: 64px 16px 16px;
		gap: 12px;
	}
	.lightbox .stage {
		aspect-ratio: auto;
		height: 100%;
		background: var(--white);
	}
	.lightbox .slide img {
		object-fit: contain;
	}
	.lightbox .nav {
		opacity: 1;
		background: var(--grey-1);
	}
	.lightbox .thumbs {
		justify-content: center;
		grid-template-columns: repeat(5, 56px);
	}

	@media (hover: none) {
		.nav,
		.expand {
			opacity: 1;
		}
		.page .nav {
			display: none;
		}
	}
	@media (max-width: 900px) {
		.page .stage {
			aspect-ratio: 4 / 5;
			margin-inline: calc(var(--gutter) * -1);
		}
		.page .thumbs {
			grid-template-columns: repeat(5, minmax(0, 1fr));
		}
		.lightbox {
			padding: 64px 0 12px;
		}
		.lightbox .nav {
			display: none;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.slide img {
			transition: none;
		}
	}
</style>
