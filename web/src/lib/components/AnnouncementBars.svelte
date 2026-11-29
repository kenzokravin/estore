<script lang="ts">
	import type { AnnouncementBar } from '$lib/types';
	import Star from './Star.svelte';

	// Announcement bars (PLAN 68): thin strips above the header, stacked in admin order. `animate` scrolls
	// the message continuously left → right (paused on hover/focus).
	// The one deliberate exception to the < 300 ms motion rule: it's ambient, not a UI transition.
	let { bars }: { bars: AnnouncementBar[] } = $props();

	/** Ink or white text, whichever reads better on the admin-picked background (WCAG relative luminance). */
	function fg(hex: string) {
		const ch = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
		const l = 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
		return l > 0.4 ? 'var(--ink)' : 'var(--white)';
	}
	/** Copies per half of the loop: each half must be wider than any screen (≥ 3000px even with narrow glyphs),
	 *  so the strip is full from the first frame — short messages just repeat more. */
	const copies = (msg: string) => Math.min(80, Math.max(4, Math.ceil(3000 / (msg.length * 7 + 50))));
	const SPEED = 45; // px/s — same calm pace whatever the message length (measured once rendered)
	let widths = $state<Record<string, number>>({});
</script>

{#each bars as b (b.id)}
	{@const style = `--bg: ${b.bg}; --fg: ${fg(b.bg)}; --t: ${Math.max(12, (widths[b.id] ?? 0) / SPEED).toFixed(1)}s`}
	<svelte:element this={b.link ? 'a' : 'div'} href={b.link ?? undefined} class="ann" class:anim={b.animate} {style} role={b.link ? undefined : 'note'}>
		{#if b.animate}
			<span class="visually-hidden">{b.message}</span>
			<!-- Sits at the loop's start (-50%, already full) and only starts moving once measured, so there's
			     no empty gap on load and no speed jump. -->
			<span class="track" class:go={!!widths[b.id]} aria-hidden="true">
				{#each [0, 1] as half (half)}
					<span class="half" bind:clientWidth={() => widths[b.id] ?? 0, (w) => half === 0 && w && (widths[b.id] = w)}>
						{#each Array(copies(b.message)) as _, i (i)}<span class="msg">{b.message}</span><span class="sep"><Star /></span>{/each}
					</span>
				{/each}
			</span>
		{:else}
			<span class="msg">{b.message}</span>
		{/if}
	</svelte:element>
{/each}

<style>
	.ann {
		display: flex;
		align-items: center;
		justify-content: center;
		min-height: 32px;
		padding: 6px var(--gutter);
		background: var(--bg);
		color: var(--fg);
		font-family: var(--font-body);
		font-size: 11px;
		font-weight: 600;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		text-align: center;
		line-height: 1.4;
		overflow: hidden;
		position: relative;
	}
	a.ann:hover .msg {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	a.ann:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}
	.anim {
		padding-inline: 0;
		justify-content: flex-start;
	}
	.track {
		display: flex;
		flex: none;
		width: max-content;
		/* moves right: start shifted left by one half, slide to 0, loop seamlessly */
		transform: translateX(-50%);
	}
	.track.go {
		animation: ltr var(--t) linear infinite;
	}
	.half {
		display: flex;
		flex: none;
	}
	.track .msg {
		white-space: nowrap;
	}
	/* Brand star between repeats; takes the bar's text colour (currentColor). */
	.sep {
		display: inline-flex;
		align-items: center;
		padding: 0 2.2em;
	}
	.sep :global(svg) {
		width: 0.66em;
		height: 0.66em;
		vertical-align: 0;
	}
	.ann:hover .track,
	.ann:focus-visible .track {
		animation-play-state: paused;
	}
	@keyframes ltr {
		from {
			transform: translateX(-50%);
		}
		to {
			transform: translateX(0);
		}
	}
</style>
