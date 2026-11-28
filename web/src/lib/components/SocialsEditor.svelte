<script lang="ts">
	import { SOCIAL_PLATFORMS, PLATFORM_LABEL, SOCIAL_ICON, type Socials, type Platform } from './SocialLinks.svelte';

	let { value = $bindable({}), followers = true, compact = false }: { value?: Socials; followers?: boolean; compact?: boolean } = $props();

	const PH: Record<Platform, string> = {
		instagram: '@handle or instagram.com/…',
		tiktok: '@handle or tiktok.com/@…',
		youtube: '@channel or youtube.com/…',
		facebook: 'page name or facebook.com/…',
		x: '@handle or x.com/…',
		website: 'yoursite.com.au'
	};
	const uid = $props.id();

	function setLink(p: Platform, v: string) {
		value = { ...value, [p]: v };
	}
	function setCount(p: Platform, v: string) {
		const n = v.trim() === '' ? undefined : Math.max(0, Math.round(Number(v.replace(/[,\s]/g, ''))));
		const f = { ...(value.followers ?? {}) };
		if (n === undefined || Number.isNaN(n)) delete f[p];
		else f[p] = n;
		value = { ...value, followers: f };
	}
</script>

<div class="se" class:compact>
	{#each SOCIAL_PLATFORMS as p (p)}
		<div class="r">
			<label class="ic" for="{uid}-{p}" title={PLATFORM_LABEL[p]}>
				<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={SOCIAL_ICON[p]} /></svg>
				<span>{PLATFORM_LABEL[p]}</span>
			</label>
			<input id="{uid}-{p}" class="link" type="text" inputmode="url" autocomplete="off" spellcheck="false" placeholder={PH[p]} value={value[p] ?? ''} oninput={(e) => setLink(p, e.currentTarget.value)} />
			{#if followers && p !== 'website'}
				<input class="cnt" type="text" inputmode="numeric" placeholder="Followers" aria-label="{PLATFORM_LABEL[p]} followers (optional)" value={value.followers?.[p] ?? ''} oninput={(e) => setCount(p, e.currentTarget.value)} />
			{:else if followers}
				<span></span>
			{/if}
		</div>
	{/each}
</div>

<style>
	.se {
		display: grid;
		gap: 8px;
	}
	.r {
		display: grid;
		grid-template-columns: 116px minmax(0, 1fr) 110px;
		gap: 8px;
		align-items: center;
	}
	.se:not(:has(.cnt)) .r {
		grid-template-columns: 116px minmax(0, 1fr);
	}
	.ic {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: 12px;
		font-weight: 500;
		color: var(--ink);
	}
	.ic svg {
		color: var(--grey-2);
		flex: none;
	}
	input {
		height: 40px;
		padding: 0 12px;
		border: 1px solid var(--grey-3);
		background: var(--white);
		font-family: var(--font-body);
		font-size: 13px;
		width: 100%;
		border-radius: 0;
	}
	input:focus {
		outline: 2px solid var(--accent);
		outline-offset: -1px;
		border-color: var(--accent);
	}
	.cnt {
		font-variant-numeric: tabular-nums;
	}
	.compact input {
		height: 34px;
	}
	@media (max-width: 560px) {
		.r {
			grid-template-columns: 1fr 96px;
		}
		.ic {
			grid-column: 1 / -1;
		}
		.se:not(:has(.cnt)) .r {
			grid-template-columns: 1fr;
		}
	}
</style>
