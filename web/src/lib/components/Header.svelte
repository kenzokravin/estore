<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { cart } from '$lib/cart.svelte';
	import Logo from './Logo.svelte';
	import Icon from './Icon.svelte';
	import CurrencySwitcher from './CurrencySwitcher.svelte';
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
	let searchInput = $state<HTMLInputElement | null>(null);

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

	$effect(() => {
		if (search) searchInput?.focus();
	});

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
	<div class="bar wrap">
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
			<span class="hide-sm"><CurrencySwitcher value={currency} id="cur-hdr" /></span>
			<button class="icon" aria-label="Search" aria-expanded={search} onclick={() => (search = !search)}><Icon name="search" size={17} /></button>
			<a class="icon hide-sm" href="/account" aria-label="Account"><Icon name="user" size={17} /></a>
			<button class="icon bag" aria-label="Cart, {cart.count} items" onclick={() => (cart.open = true)}>
				<Icon name="bag" size={17} />
				{#if cart.count > 0}<span class="badge">{cart.count}</span>{/if}
			</button>
		</div>
	</div>

	{#if search}
		<form class="search wrap" role="search" onsubmit={submit}>
			<label class="visually-hidden" for="site-search">Search products</label>
			<input id="site-search" bind:this={searchInput} bind:value={q} placeholder="Search Products" autocomplete="off" />
			<button class="btn" type="submit">Search</button>
		</form>
	{/if}

	{#if menu}
		<button class="scrim" aria-label="Close menu" tabindex="-1" onclick={() => (menu = false)} transition:fade={{ duration: dur }}></button>
		<div class="drawer" id="mobile-menu" role="dialog" aria-modal="true" aria-label="Menu" transition:fly={{ x: -320, duration: dur, opacity: 1 }}>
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
		height: var(--header-h);
		display: grid;
		grid-template-columns: 1fr auto 1fr;
		align-items: center;
		gap: 16px;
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
		grid-column: 3;
		justify-self: end;
		display: flex;
		align-items: center;
		gap: 2px;
	}
	.tools .hide-sm:first-child {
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
		top: 5px;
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
	.search {
		display: flex;
		gap: 8px;
		padding-block: 12px 20px;
	}
	.search input {
		flex: 1;
		height: 48px;
		border: 0;
		border-bottom: var(--rule-ink);
		font-family: var(--font-head);
		font-size: 22px;
		text-transform: uppercase;
		letter-spacing: -0.01em;
		background: transparent;
		outline-offset: 4px;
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
			gap: 8px;
		}
		.nav {
			display: none;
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
