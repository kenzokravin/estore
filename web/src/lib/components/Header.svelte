<script lang="ts">
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { cart } from '$lib/cart.svelte';
	import Logo from './Logo.svelte';
	import Icon from './Icon.svelte';
	import CurrencySwitcher from './CurrencySwitcher.svelte';
	import type { ActiveSale } from '$lib/types';

	let { currency, overlay = false, sale = null }: { currency: string; overlay?: boolean; sale?: ActiveSale | null } = $props();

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

	let scrolled = $state(false);
	let menu = $state(false);
	let search = $state(false);
	let q = $state('');
	let searchInput = $state<HTMLInputElement | null>(null);

	const solid = $derived(!overlay || scrolled || menu || search);

	const base = [
		{ href: '/shop', label: 'Shop', sale: false },
		{ href: '/collections', label: 'Collections', sale: false },
		{ href: '/journal', label: 'Journal', sale: false },
		{ href: '/about', label: 'About', sale: false }
	];
	const nav = $derived(sale?.live ? [{ href: '/sale', label: 'Sale', sale: true }, ...base] : base);

	const active = (href: string) => page.url.pathname === href || page.url.pathname.startsWith(href + '/');

	$effect(() => {
		const onScroll = () => (scrolled = window.scrollY > 24);
		onScroll();
		window.addEventListener('scroll', onScroll, { passive: true });
		return () => window.removeEventListener('scroll', onScroll);
	});

	$effect(() => {
		// close menus on navigation
		void page.url.pathname;
		menu = false;
		search = false;
	});

	$effect(() => {
		if (search) searchInput?.focus();
	});

	function submit(e: SubmitEvent) {
		e.preventDefault();
		if (!q.trim()) return;
		goto(`/shop?q=${encodeURIComponent(q.trim())}`);
	}
</script>

<header class="hdr" class:solid class:overlay>
	{#if sale?.live && sale.banner_text && !bannerHidden}
		<div class="banner" role="region" aria-label="Sale announcement">
			<a href="/sale">{sale.banner_text} <span class="shop">Shop The Sale</span></a>
			<button aria-label="Dismiss announcement" onclick={dismissBanner}><Icon name="close" size={14} /></button>
		</div>
	{/if}
	<div class="bar wrap">
		<button class="icon menu-btn" aria-label={menu ? 'Close menu' : 'Open menu'} aria-expanded={menu} onclick={() => (menu = !menu)}>
			<Icon name={menu ? 'close' : 'menu'} />
		</button>

		<a class="logo" href="/" aria-label="Southstar home"><Logo /></a>

		<nav class="nav" aria-label="Primary">
			{#each nav as n (n.href)}
				<a href={n.href} class:active={active(n.href)} class:sale={n.sale} aria-current={active(n.href) ? 'page' : undefined}>{n.label}</a>
			{/each}
		</nav>

		<div class="tools">
			<span class="hide-sm"><CurrencySwitcher value={currency} id="cur-hdr" /></span>
			<button class="icon" aria-label="Search" aria-expanded={search} onclick={() => (search = !search)}><Icon name="search" /></button>
			<a class="icon hide-sm" href="/account" aria-label="Account"><Icon name="user" /></a>
			<button class="icon bag" aria-label="Cart, {cart.count} items" onclick={() => (cart.open = true)}>
				<Icon name="bag" />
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
		<nav class="drawer" aria-label="Mobile">
			{#each nav as n (n.href)}<a href={n.href} class:sale={n.sale}>{n.label}</a>{/each}
			<a href="/account">Account</a>
			<a href="/operators">Commercial Operators</a>
			<div class="drawer-cur"><span class="label">Currency</span><CurrencySwitcher value={currency} id="cur-mob" /></div>
		</nav>
	{/if}
</header>

<style>
	.hdr {
		position: sticky;
		top: 0;
		z-index: 50;
		color: var(--ink);
		background: var(--white);
		border-bottom: var(--rule);
		transition:
			background var(--dur) var(--ease),
			color var(--dur) var(--ease),
			border-color var(--dur) var(--ease);
	}
	.hdr.overlay {
		position: fixed;
		inset: 0 0 auto 0;
	}
	.hdr.overlay:not(.solid) {
		background: transparent;
		color: var(--white);
		border-color: transparent;
	}
	.bar {
		height: var(--header-h);
		display: grid;
		grid-template-columns: 1fr auto 1fr;
		align-items: center;
		gap: 24px;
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
		gap: 32px;
	}
	.nav a {
		font-family: var(--font-mono);
		font-size: 12px;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		position: relative;
		padding: 6px 0;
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
	.nav a.sale,
	.drawer a.sale,
	.hdr.overlay:not(.solid) .nav a.sale {
		color: var(--accent);
	}
	.banner {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 12px;
		min-height: 36px;
		padding: 6px 48px;
		position: relative;
		background: var(--accent);
		color: var(--white);
		font-family: var(--font-mono);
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
		width: 32px;
		height: 32px;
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
		gap: 8px;
	}
	.icon {
		display: inline-grid;
		place-items: center;
		width: 40px;
		height: 40px;
		background: none;
		border: 0;
		color: inherit;
		cursor: pointer;
		position: relative;
	}
	.badge {
		position: absolute;
		top: 4px;
		right: 2px;
		min-width: 17px;
		height: 17px;
		padding: 0 4px;
		border-radius: 9px;
		background: var(--accent);
		color: var(--white);
		font-family: var(--font-mono);
		font-size: 10px;
		line-height: 17px;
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
	.drawer {
		display: grid;
		padding: 8px var(--gutter) 32px;
		border-top: var(--rule);
		background: var(--white);
		color: var(--ink);
	}
	.drawer a {
		font-family: var(--font-head);
		font-size: 28px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: -0.02em;
		padding: 12px 0;
		border-bottom: var(--rule);
	}
	.drawer-cur {
		display: flex;
		justify-content: space-between;
		align-items: center;
		padding-top: 20px;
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
			margin-left: -10px;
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
