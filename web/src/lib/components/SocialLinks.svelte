<script lang="ts" module>
	export const SOCIAL_PLATFORMS = ['instagram', 'tiktok', 'youtube', 'facebook', 'x', 'website'] as const;
	export type Platform = (typeof SOCIAL_PLATFORMS)[number];
	export type Socials = Partial<Record<Platform, string>> & { followers?: Partial<Record<Platform, number>> };
	export const PLATFORM_LABEL: Record<Platform, string> = {
		instagram: 'Instagram',
		tiktok: 'TikTok',
		youtube: 'YouTube',
		facebook: 'Facebook',
		x: 'X',
		website: 'Website'
	};
	// Hand-drawn 16px line marks (1.5 stroke) — simplified, not brand logos.
	export const SOCIAL_ICON: Record<Platform, string> = {
		instagram: 'M4.75 2.25h6.5a2.5 2.5 0 0 1 2.5 2.5v6.5a2.5 2.5 0 0 1-2.5 2.5h-6.5a2.5 2.5 0 0 1-2.5-2.5v-6.5a2.5 2.5 0 0 1 2.5-2.5zM8 10.75a2.75 2.75 0 1 0 0-5.5 2.75 2.75 0 0 0 0 5.5zM11.5 4.5h.01',
		tiktok: 'M9.25 2.25v8a2.5 2.5 0 1 1-2.5-2.5M9.25 2.25c.25 1.75 1.5 3 3.5 3.25',
		youtube: 'M2.25 5.25c0-1.25.75-2 2-2.25 2.25-.25 5.25-.25 7.5 0 1.25.25 2 1 2 2.25v5.5c0 1.25-.75 2-2 2.25-2.25.25-5.25.25-7.5 0-1.25-.25-2-1-2-2.25zM6.75 5.75v4.5L10.5 8z',
		facebook: 'M10.5 2.5H9.25a2.5 2.5 0 0 0-2.5 2.5v8.5M5 7.5h5',
		x: 'M3 2.75l10 10.5M13 2.75 3 13.25',
		website: 'M8 13.75a5.75 5.75 0 1 0 0-11.5 5.75 5.75 0 0 0 0 11.5zM2.25 8h11.5M8 2.25c1.5 1.5 2.25 3.5 2.25 5.75S9.5 12.25 8 13.75M8 2.25C6.5 3.75 5.75 5.75 5.75 8S6.5 12.25 8 13.75'
	};
	export function compactNum(n: number) {
		return n >= 1e6 ? `${+(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${+(n / 1e3).toFixed(1)}k` : String(n);
	}
</script>

<script lang="ts">
	let { socials, size = 16, counts = false }: { socials: Socials | null | undefined; size?: number; counts?: boolean } = $props();
	const links = $derived(SOCIAL_PLATFORMS.filter((p) => typeof socials?.[p] === 'string' && socials[p]!.startsWith('https://')));
</script>

{#if links.length}
	<span class="socials">
		{#each links as p (p)}
			<a
				href={socials![p]}
				target="_blank"
				rel="noopener noreferrer nofollow"
				class="s"
				title="{PLATFORM_LABEL[p]}: {socials![p]!.replace(/^https:\/\//, '')}"
				aria-label="{PLATFORM_LABEL[p]} (opens in a new tab)"
			>
				<svg width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={SOCIAL_ICON[p]} /></svg>
				{#if counts && socials?.followers?.[p]}<span class="n">{compactNum(socials.followers[p]!)}</span>{/if}
			</a>
		{/each}
	</span>
{/if}

<style>
	.socials {
		display: inline-flex;
		flex-wrap: nowrap;
		gap: 4px;
		vertical-align: middle;
	}
	.s {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		padding: 4px;
		color: var(--grey-2);
		transition: color var(--dur-fast) var(--ease);
	}
	.s:hover,
	.s:focus-visible {
		color: var(--ink);
	}
	.n {
		font-size: 11px;
		font-variant-numeric: tabular-nums;
		color: var(--ink);
	}
</style>
