<script lang="ts">
	import type { AnnouncementBar } from '$lib/types';

	// Announcement bars (PLAN 68): thin strips above the header, stacked in admin order. `animate` scrolls
	// the message continuously left → right (paused on hover/focus; static under reduced motion).
	// The one deliberate exception to the < 300 ms motion rule: it's ambient, not a UI transition.
	let { bars }: { bars: AnnouncementBar[] } = $props();

	/** Ink or white text, whichever reads better on the admin-picked background (WCAG relative luminance). */
	function fg(hex: string) {
		const ch = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
		const l = 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
		return l > 0.4 ? 'var(--ink)' : 'var(--white)';
	}
	const COPIES = 6; // per half of the loop; plenty to cover a wide screen at any message length
	const SPEED = 45; // px/s — same calm pace whatever the message length (measured once rendered)
	let widths = $state<Record<string, number>>({});
</script>

{#each bars as b (b.id)}
	{@const secs = widths[b.id] ? widths[b.id] / SPEED : b.message.length * COPIES * 0.2}
	{@const style = `--bg: ${b.bg}; --fg: ${fg(b.bg)}; --t: ${Math.max(12, secs).toFixed(1)}s`}
	<svelte:element this={b.link ? 'a' : 'div'} href={b.link ?? undefined} class="ann" class:anim={b.animate} {style} role={b.link ? undefined : 'note'}>
		{#if b.animate}
			<span class="visually-hidden">{b.message}</span>
			<span class="track" aria-hidden="true">
				{#each [0, 1] as half (half)}
					<span class="half" bind:clientWidth={() => widths[b.id] ?? 0, (w) => half === 0 && w && (widths[b.id] = w)}>
						{#each Array(COPIES) as _, i (i)}<span class="msg">{b.message}</span><span class="sep">✦</span>{/each}
					</span>
				{/each}
			</span>
			<span class="still" aria-hidden="true">{b.message}</span>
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
	a.ann:hover .msg,
	a.ann:hover .still {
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
		width: max-content;
		/* moves right: start shifted left by one half, slide to 0, loop seamlessly */
		animation: ltr var(--t) linear infinite;
	}
	.half {
		display: flex;
		flex: none;
	}
	.track .msg {
		white-space: nowrap;
	}
	.sep {
		padding: 0 2.2em;
		opacity: 0.7;
	}
	.ann:hover .track,
	.ann:focus-visible .track {
		animation-play-state: paused;
	}
	.still {
		display: none;
	}
	@keyframes ltr {
		from {
			transform: translateX(-50%);
		}
		to {
			transform: translateX(0);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.anim {
			justify-content: center;
			padding-inline: var(--gutter);
		}
		.track {
			display: none;
		}
		.still {
			display: inline;
		}
	}
</style>
