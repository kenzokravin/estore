<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { cart } from '$lib/cart.svelte';
	import Logo from './Logo.svelte';
	import Icon from './Icon.svelte';
	import CurrencySwitcher from './CurrencySwitcher.svelte';
	import SearchOverlay from './SearchOverlay.svelte';
	import { MENU } from '$lib/nav';
	import { fade, fly } from 'svelte/transition';
	import { prefersReducedMotion } from 'svelte/motion';
	import type { ActiveSale } from '$lib/types';

	let { currency, sale = null }: { currency: string; sale?: ActiveSale | null } = $props();

	const BANNER_KEY = 'ss_banner_dismissed';
	let bannerHidden = $state(false);
	$effect(() => {
		try {
			bannerHidden = !!sale?.banner_text && localStorage.getItem(BANNER_KEY) === sale.banner_text;
		} catch {
			/* storage blocked */
		}
	});
	function dismissBanner() {
		bannerHidden = true;
		try {
			localStorage.setItem(BANNER_KEY, sale?.banner_text ?? '');
		} catch {
			/* ignore */
		}
	}

	let menu = $state(false);
	let search = $state(false);
	let q = $state('');

	const base = [
		{ href: '/shop', label: 'Shop', sale: false },
		{ href: '/collections', label: 'Collections', sale: false },
		{ href: '/journal', label: 'Journal', sale: false },
		{ href: '/about', label: 'About', sale: false }
	];
	const nav = $derived(sale?.live ? [{ href: '/sale', label: 'Sale', sale: true }, ...base] : base);

	const active = (href: string) => page.url.pathname === href || page.url.pathname.startsWith(href + '/');

	$effect(() => {
		// close menus on navigation
		void page.url.pathname;
		menu = false;
		search = false;
	});

	// Full-page search overlay (SearchOverlay). Focus returns to whichever trigger opened it.
	let opener: HTMLElement | null = null;
	function openSearch(e: MouseEvent) {
		opener = e.currentTarget as HTMLElement;
		search = true;
	}

	// Drawer: lock page scroll, Esc closes, focus the close button on open.
	let closeBtn = $state<HTMLButtonElement | null>(null);
	$effect(() => {
		if (!menu) return;
		const prev = document.body.style.overflow;
		document.body.style.overflow = 'hidden';
		closeBtn?.focus();
		const onKey = (e: KeyboardEvent) => e.key === 'Escape' && (menu = false);
		document.addEventListener('keydown', onKey);
		return () => {
			document.body.style.overflow = prev;
			document.removeEventListener('keydown', onKey);
		};
	});
	// Overlays animate in only; closing snaps shut (no out: transition).
	const dur = $derived(prefersReducedMotion.current ? 0 : 220);

	function submit(e: SubmitEvent) {
		e.preventDefault();
		if (!q.trim()) return;
		goto(`/shop?q=${encodeURIComponent(q.trim())}`);
	}
</script>

<header class="hdr">
	{#if sale?.live && sale.banner_text && !bannerHidden}
		<div class="banner" role="region" aria-label="Sale announcement">
			<a href="/sale">{sale.banner_text} <span class="shop">Shop The Sale</span></a>
			<button aria-label="Dismiss announcement" onclick={dismissBanner}><Icon name="close" size={14} /></button>
		</div>
	{/if}
	<div class="bar wrap wide">
		<button class="icon menu-btn" aria-label="Open menu" aria-expanded={menu} aria-controls="mobile-menu" onclick={() => (menu = true)}>
			<Icon name="menu" size={17} />
		</button>

		<a class="logo" href="/" aria-label="Southstar home"><Logo /></a>

		<nav class="nav" aria-label="Primary">
			{#each nav as n (n.href)}
				<a href={n.href} class:active={active(n.href)} class:sale={n.sale} aria-current={active(n.href) ? 'page' : undefined}>{n.label}</a>
			{/each}
		</nav>

		<div class="tools">
			<button type="button" class="pill" aria-haspopup="dialog" aria-expanded={search} onclick={openSearch}>
				<Icon name="search" size={16} /><span>Search for products...</span>
			</button>
			<span class="hide-sm"><CurrencySwitcher value={currency} id="cur-hdr" /></span>
			<button class="icon search-btn" aria-label="Search" aria-haspopup="dialog" aria-expanded={search} onclick={openSearch}><Icon name="search" size={17} /></button>
			<a class="icon hide-sm" href="/account" aria-label="Account"><Icon name="user" size={17} /></a>
			<button class="icon bag" aria-label="Cart, {cart.count} items" onclick={() => (cart.open = true)}>
				<Icon name="bag" size={17} />
				{#if cart.count > 0}<span class="badge">{cart.count}</span>{/if}
			</button>
		</div>
	</div>

	<SearchOverlay bind:open={search} onclose={() => opener?.focus()} />

	{#if menu}
		<button class="scrim" aria-label="Close menu" tabindex="-1" onclick={() => (menu = false)} in:fade={{ duration: dur }}></button>
		<div class="drawer" id="mobile-menu" role="dialog" aria-modal="true" aria-label="Menu" in:fly={{ x: -320, duration: dur, opacity: 1 }}>
			<div class="drawer-top">
				<a class="logo" href="/" aria-label="Southstar home"><Logo /></a>
				<button class="icon" bind:this={closeBtn} aria-label="Close menu" onclick={() => (menu = false)}><Icon name="close" size={17} /></button>
			</div>
			<form class="drawer-search" role="search" onsubmit={submit}>
				<label class="visually-hidden" for="menu-search">Search products</label>
				<Icon name="search" size={15} />
				<input id="menu-search" size="1" bind:value={q} placeholder="Search Products" autocomplete="off" enterkeyhint="search" />
			</form>
			<nav class="drawer-body" aria-label="Mobile">
				<div class="primary">
					{#if sale?.live}<a href="/sale" class="sale">Sale</a>{/if}
					<a href="/shop">Shop All</a>
				</div>
				{#each MENU as sec (sec.title)}
					<section>
						<h2 class="label">{sec.title}</h2>
						<ul>
							{#each sec.links as l (l.href)}<li><a href={l.href} aria-current={active(l.href) ? 'page' : undefined}>{l.label}</a></li>{/each}
						</ul>
					</section>
				{/each}
			</nav>
			<div class="drawer-foot">
				<a href="/account">Account</a>
				<CurrencySwitcher value={currency} id="cur-mob" />
			</div>
		</div>
	{/if}
</header>

<style>
	.hdr {
		position: sticky;
		top: 0;
		z-index: 50;
		color: var(--ink);
		background: var(--white);
		border-bottom: 1px solid var(--grey-3);
	}
	.bar {
		position: relative;
		z-index: 1;
		background: var(--white);
		height: var(--header-h);
		display: grid;
		/* desktop: logo · nav · spacer · tools (search pill + icons) */
		grid-template-columns: auto auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 32px;
	}
	.pill {
		width: clamp(212px, 18vw, 260px); /* min fits the full placeholder */
		margin-right: 16px;
		border: 0;
		font: inherit;
		text-align: left;
		cursor: text;
		display: flex;
		align-items: center;
		gap: 10px;
		height: 32px;
		padding: 0 16px;
		border-radius: 999px;
		background: var(--grey-1);
		color: var(--grey-2);
		transition:
			background var(--dur-fast) var(--ease),
			box-shadow var(--dur-fast) var(--ease);
	}
	.pill:hover {
		background: color-mix(in srgb, var(--grey-1), var(--ink) 4%);
	}
	.pill:focus-visible {
		outline: none;
		box-shadow: 0 0 0 2px var(--accent);
	}
	.pill span {
		font-size: 14px;
		color: var(--grey-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.icon.search-btn {
		display: none; /* desktop uses the pill; the icon + overlay is for ≤ 900px */
	}
	.logo {
		height: 15px;
		width: 99px; /* explicit: svg min-content would otherwise be 300px */
		display: block;
		justify-self: start;
		grid-column: 1;
		grid-row: 1;
	}
	.logo :global(svg) {
		width: 100%;
	}
	.nav {
		grid-column: 2;
		grid-row: 1;
		display: flex;
		gap: 26px;
	}
	.nav a {
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 12px;
		font-weight: 600;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		position: relative;
		padding: 3px 0;
	}
	.nav a::after {
		content: '';
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
		height: 1px;
		background: currentColor;
		transform: scaleX(0);
		transform-origin: left;
		transition: transform var(--dur) var(--ease);
	}
	.nav a:hover::after,
	.nav a.active::after {
		transform: scaleX(1);
	}
	.nav a.sale {
		color: var(--accent);
	}
	.banner {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 12px;
		min-height: 30px;
		padding: 5px 44px;
		position: relative;
		z-index: 1;
		background: var(--accent);
		color: var(--white);
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		text-align: center;
	}
	.banner .shop {
		text-decoration: underline;
		text-underline-offset: 3px;
		margin-left: 8px;
	}
	.banner button {
		position: absolute;
		right: 8px;
		top: 50%;
		translate: 0 -50%;
		width: 28px;
		height: 28px;
		display: grid;
		place-items: center;
		border: 0;
		background: none;
		color: inherit;
		cursor: pointer;
	}
	.tools {
		grid-column: 4;
		grid-row: 1;
		justify-self: end;
		display: flex;
		align-items: center;
		gap: 2px;
	}
	.tools .hide-sm:nth-child(2) {
		margin-right: 8px;
	}
	.icon {
		display: inline-grid;
		place-items: center;
		width: 32px;
		height: var(--header-h);
		background: none;
		border: 0;
		color: inherit;
		cursor: pointer;
		position: relative;
	}
	.badge {
		position: absolute;
		top: calc(50% - 11px); /* same offset from the icon at any --header-h */
		right: 1px;
		min-width: 14px;
		height: 14px;
		padding: 0 3px;
		border-radius: 7px;
		background: var(--accent);
		color: var(--white);
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 9px;
		line-height: 14px;
		text-align: center;
	}
	.menu-btn {
		display: none;
	}
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 60;
		border: 0;
		padding: 0;
		background: rgb(10 10 10 / 0.4);
		cursor: pointer;
	}
	.drawer {
		position: fixed;
		inset: 0 auto 0 0;
		z-index: 61;
		width: min(65vw, 420px);
		min-width: 260px;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		grid-template-rows: auto auto 1fr auto;
		background: var(--white);
		color: var(--ink);
		border-right: 1px solid var(--ink);
	}
	.drawer-top {
		height: var(--header-h);
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 0 4px 0 20px;
		border-bottom: var(--rule);
	}
	.drawer-search {
		display: flex;
		align-items: center;
		gap: 10px;
		margin: 12px 20px 0;
		padding: 0 12px;
		height: 40px;
		border: 1px solid var(--grey-3);
		color: var(--grey-2);
		transition: border-color var(--dur-fast) var(--ease);
	}
	.drawer-search:focus-within {
		border-color: var(--ink);
		color: var(--ink);
	}
	.drawer-search input {
		flex: 1;
		min-width: 0;
		height: 100%;
		border: 0;
		outline: none;
		background: none;
		font: inherit;
		font-size: 15px;
		color: var(--ink);
	}
	.drawer-body {
		overflow-y: auto;
		overscroll-behavior: contain;
		padding: 8px 20px 24px;
	}
	.primary a {
		display: block;
		font-family: var(--font-head);
		font-size: 22px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: -0.01em;
		padding: 10px 0;
		border-bottom: var(--rule);
	}
	.primary a.sale {
		color: var(--accent);
	}
	section {
		padding: 16px 0 12px;
		border-bottom: var(--rule);
	}
	section h2 {
		margin: 0 0 6px;
		color: var(--grey-2);
	}
	section ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	section a {
		display: block;
		padding: 7px 0;
		font-size: 15px;
		font-weight: 500;
	}
	section a[aria-current='page'] {
		text-decoration: underline;
		text-underline-offset: 4px;
	}
	.drawer-foot {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 12px;
		padding: 14px 20px;
		border-top: var(--rule);
		font-size: 12px;
		font-weight: 600;
		letter-spacing: 0.1em;
		text-transform: uppercase;
	}

	@media (max-width: 900px) {
		.bar {
			grid-template-columns: 1fr auto 1fr;
			gap: 8px;
		}
		.nav,
		.pill {
			display: none;
		}
		.tools {
			grid-column: 3;
		}
		.icon.search-btn {
			display: inline-grid;
		}
		.menu-btn {
			display: inline-grid;
			grid-column: 1;
			grid-row: 1;
			justify-self: start;
			margin-left: -8px;
		}
		.logo {
			grid-column: 2;
			justify-self: center;
		}
		.hide-sm {
			display: none;
		}
	}
</style>
