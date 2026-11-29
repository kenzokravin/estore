<script lang="ts">
	import '$lib/admin/admin.css';
	import { onMount, tick } from 'svelte';
	import { page } from '$app/state';
	import { goto, afterNavigate } from '$app/navigation';
	import Logo from '$lib/components/Logo.svelte';
	import Star from '$lib/components/Star.svelte';
	import Icon from '$lib/admin/Icon.svelte';
	import StepUp from '$lib/admin/StepUp.svelte';
	import { adm } from '$lib/admin/api';
	import { navFor, owner, ROLE_LABEL, type NavGroup } from '$lib/admin/roles';
	import { todo, refreshTodo, badge } from '$lib/admin/todo.svelte';

	let { data, children } = $props();

	const nav = $derived(navFor(data.me?.role));
	const path = $derived(page.url.pathname);
	const current = $derived(owner(path));
	const activeGroup = $derived(nav.find((g) => g.items.some((i) => i.href === current?.href))?.id);
	const isActive = (href: string) => current?.href === href;

	// ── persisted UI state (localStorage can throw: private mode, blocked storage) ──
	const KEY = 'ss_admin_nav';
	let openGroups = $state<Record<string, boolean>>({});
	let collapsed = $state(false);
	let drawer = $state(false);
	let ready = $state(false);
	let mqRail = $state(false);
	let mobile = $state(false);
	const rail = $derived(!mobile && (collapsed || mqRail));

	onMount(() => {
		try {
			const s = JSON.parse(localStorage.getItem(KEY) ?? '{}');
			if (s && typeof s === 'object') {
				openGroups = s.groups ?? {};
				collapsed = !!s.collapsed;
			}
		} catch {
			/* storage unavailable — defaults */
		}
		ready = true;
		const mq = window.matchMedia('(max-width: 1100px) and (min-width: 721px)');
		const mm = window.matchMedia('(max-width: 720px)');
		const sync = () => {
			mqRail = mq.matches;
			mobile = mm.matches;
		};
		sync();
		mq.addEventListener('change', sync);
		mm.addEventListener('change', sync);
		return () => {
			mq.removeEventListener('change', sync);
			mm.removeEventListener('change', sync);
		};
	});

	function save() {
		try {
			localStorage.setItem(KEY, JSON.stringify({ groups: openGroups, collapsed }));
		} catch {
			/* ignore */
		}
	}

	const isOpen = (g: NavGroup) => g.id === activeGroup || openGroups[g.id] !== false;
	function toggleGroup(g: NavGroup) {
		openGroups = { ...openGroups, [g.id]: !isOpen(g) };
		save();
	}
	function toggleRail() {
		collapsed = !collapsed;
		tip = null;
		save();
	}

	// ── To-Do badge ──
	const b = $derived(badge(todo.data));
	afterNavigate(() => {
		drawer = false;
		if (data.me && !data.me.totp_required && !data.demo) refreshTodo();
	});
	onMount(() => {
		const t = setInterval(() => data.me && !data.me.totp_required && !data.demo && refreshTodo(), 60_000);
		return () => clearInterval(t);
	});

	// ── rail tooltips (fixed, so the scrolling sidebar can't clip them) ──
	let tip = $state<{ label: string; x: number; y: number } | null>(null);
	let sideEl = $state<HTMLElement | null>(null);
	function showTip(e: Event, label: string) {
		if (!rail) return;
		const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
		tip = { label, x: r.right + 8, y: r.top + r.height / 2 };
	}
	const hideTip = () => (tip = null);

	// ── mobile drawer ──
	let menuBtn = $state<HTMLButtonElement | null>(null);
	async function openDrawer() {
		drawer = true;
		await tick();
		sideEl?.querySelector<HTMLElement>('a, button')?.focus();
	}
	function closeDrawer() {
		drawer = false;
		menuBtn?.focus();
	}
	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape' && drawer) closeDrawer();
	}

	async function logout() {
		await adm.post('/logout').catch(() => {});
		await goto('/admin', { invalidateAll: true });
	}
</script>

<svelte:head>
	<meta name="robots" content="noindex,nofollow" />
	<title>Admin | Southstar</title>
</svelte:head>
<svelte:window onkeydown={onKey} />

{#snippet badgeEl(compact: boolean)}
	{#if b}<span class="badge" class:hot={b.hot} class:compact aria-label="{b.n} open To-Do items">{b.n > 99 ? '99+' : b.n}</span>{/if}
{/snippet}

{#if data.me}
	<div class="shell" class:collapsed class:ready>
		<header class="topbar">
			<button class="icon-btn" bind:this={menuBtn} onclick={openDrawer} aria-label="Open menu" aria-expanded={drawer} aria-controls="admin-side"><Icon name="menu" /></button>
			<a class="brand" href="/admin" aria-label="Admin home"><Star /> <span class="logo"><Logo /></span></a>
			<a class="top-todo" href="/admin" aria-label="To-Do">{@render badgeEl(false)}</a>
		</header>
		{#if drawer}<button class="scrim" aria-label="Close menu" onclick={closeDrawer}></button>{/if}

		<aside class="side" id="admin-side" class:open={drawer} bind:this={sideEl} aria-label="Admin navigation">
			<div class="side-head">
				<a class="brand" href="/admin" aria-label="Admin home"><Star /> <span class="logo"><Logo /></span></a>
				<button class="icon-btn rail-btn" onclick={toggleRail} aria-label={collapsed ? 'Expand sidebar' : 'Collapse sidebar'} aria-pressed={collapsed}>
					<Icon name="rail" />
				</button>
				<button class="icon-btn close-btn" onclick={closeDrawer} aria-label="Close menu"><Icon name="close" /></button>
			</div>
			<nav>
				{#each nav as g (g.id)}
					{@const open = isOpen(g)}
					<div class="grp" class:open>
						<button class="grp-btn" onclick={() => toggleGroup(g)} aria-expanded={open} aria-controls="grp-{g.id}">
							<span class="grp-label">{g.label}</span>
							<span class="chev"><Icon name="chevron" size={12} /></span>
						</button>
						<div class="grp-items" id="grp-{g.id}">
							<div class="grp-inner">
								{#each g.items as n (n.href)}
									<a
										href={n.href}
										class="item"
										class:on={isActive(n.href)}
										aria-current={isActive(n.href) ? 'page' : undefined}
										aria-label={n.label}
										tabindex={open || rail ? undefined : -1}
										onpointerenter={(e) => showTip(e, n.label)}
										onpointerleave={hideTip}
										onfocus={(e) => showTip(e, n.label)}
										onblur={hideTip}
									>
										<Icon name={n.icon} />
										<span class="item-label">{n.label}</span>
										{#if n.badge === 'todo'}{@render badgeEl(true)}{/if}
									</a>
								{/each}
							</div>
						</div>
					</div>
				{/each}
			</nav>
			<div class="me">
				{#if data.me.totp_required}<p class="label warn">2FA Setup Required</p>{/if}
				<div class="me-row">
					<span class="avatar" aria-hidden="true">{data.me.email.slice(0, 1).toUpperCase()}</span>
					<div class="me-text">
						<p class="email">{data.me.email}</p>
						<p class="label role">{ROLE_LABEL[data.me.role] ?? data.me.role}</p>
					</div>
				</div>
				<a class="item" href="/" onpointerenter={(e) => showTip(e, 'Back To Site')} onpointerleave={hideTip} aria-label="Back To Site">
					<Icon name="site" /><span class="item-label">Back To Site</span>
				</a>
				<button class="item out" onclick={logout} onpointerenter={(e) => showTip(e, 'Sign Out')} onpointerleave={hideTip} aria-label="Sign Out">
					<Icon name="login" /><span class="item-label">Sign Out</span>
				</button>
			</div>
		</aside>
		<div class="main">
			{#if data.demo}<div class="a-banner">Demo mode — api unreachable, showing mock data. Changes will not save.</div>{/if}
			{@render children()}
		</div>
	</div>
	<StepUp />
	{#if tip}<div class="rail-tip" role="tooltip" style="left:{tip.x}px;top:{tip.y}px">{tip.label}</div>{/if}
{:else}
	{@render children()}
{/if}

<style>
	.shell {
		--side-w: 236px;
		--rail-w: 56px;
		--col: var(--side-w); /* current sidebar width: full, or rail when collapsed / tablet */
		display: grid;
		grid-template-columns: var(--col) minmax(0, 1fr);
		min-height: 100vh;
	}
	.topbar,
	.scrim,
	.side-head .close-btn {
		display: none;
	}
	/* Fixed, not sticky: always spans the viewport top to bottom and scrolls on its own,
	   independent of the page (sticky breaks under body overflow-x on some mobile browsers). */
	.side {
		position: fixed;
		inset: 0 auto 0 0;
		z-index: 30;
		width: var(--col);
		height: 100vh;
		height: 100dvh;
		overscroll-behavior: contain;
		overflow-y: auto;
		overflow-x: hidden;
		display: flex;
		flex-direction: column;
		background: var(--white);
		border-right: 1px solid var(--grey-3);
		scrollbar-width: thin;
	}
	.side-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
		height: 56px;
		padding: 0 10px 0 18px;
		border-bottom: 1px solid var(--grey-3);
		flex: none;
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 10px;
		color: var(--accent);
		min-width: 0;
	}
	.logo {
		height: 11px;
		color: var(--ink);
	}
	.icon-btn {
		display: inline-grid;
		place-items: center;
		width: 32px;
		height: 32px;
		border: 0;
		background: none;
		color: var(--grey-2);
		cursor: pointer;
		transition:
			color var(--dur-fast) var(--ease),
			background var(--dur-fast) var(--ease);
	}
	.icon-btn:hover {
		color: var(--ink);
		background: var(--grey-1);
	}
	nav {
		flex: 1;
		padding: 8px 0 16px;
	}
	.grp + .grp {
		border-top: 1px solid var(--grey-1);
	}
	.grp-btn {
		display: flex;
		align-items: center;
		justify-content: space-between;
		width: 100%;
		padding: 12px 14px 6px 18px;
		border: 0;
		background: none;
		cursor: pointer;
		color: var(--grey-2);
		font-family: var(--font-body);
		font-size: 10px;
		font-weight: 600;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		text-align: left;
	}
	.grp-btn:hover {
		color: var(--ink);
	}
	.chev {
		display: grid;
		transition: transform var(--dur) var(--ease);
	}
	.grp.open .chev {
		transform: rotate(90deg);
	}
	.grp-items {
		display: grid;
		grid-template-rows: 0fr;
		transition: grid-template-rows var(--dur) var(--ease);
	}
	.grp.open .grp-items {
		grid-template-rows: 1fr;
	}
	.grp-inner {
		overflow: hidden;
		min-height: 0;
		padding-bottom: 2px;
	}
	.grp.open .grp-inner {
		padding-bottom: 8px;
	}
	.item {
		position: relative;
		display: flex;
		align-items: center;
		gap: 12px;
		width: 100%;
		height: 34px;
		padding: 0 14px 0 18px;
		border: 0;
		background: none;
		color: var(--ink);
		font-family: var(--font-body);
		font-size: 13px;
		text-align: left;
		cursor: pointer;
		white-space: nowrap;
		transition:
			background var(--dur-fast) var(--ease),
			color var(--dur-fast) var(--ease);
	}
	.item :global(.ico) {
		color: var(--grey-2);
		transition: color var(--dur-fast) var(--ease);
	}
	.item:hover {
		background: var(--grey-1);
	}
	.item:hover :global(.ico) {
		color: var(--ink);
	}
	.item.on {
		background: var(--grey-1);
		font-weight: 600;
	}
	.item.on::before {
		content: '';
		position: absolute;
		left: 0;
		top: 6px;
		bottom: 6px;
		width: 2px;
		background: var(--accent);
	}
	.item.on :global(.ico) {
		color: var(--ink);
	}
	.item-label {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.badge {
		display: inline-grid;
		place-items: center;
		min-width: 20px;
		height: 18px;
		padding: 0 5px;
		background: var(--grey-3);
		color: var(--ink);
		font-family: var(--font-body);
		font-size: 10px;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	.badge.hot {
		background: var(--accent);
		color: var(--white);
	}
	.me {
		flex: none;
		padding: 12px 0 14px;
		border-top: 1px solid var(--grey-3);
	}
	.me p {
		margin: 0;
	}
	.me-row {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 0 14px 8px 18px;
	}
	.avatar {
		flex: none;
		display: grid;
		place-items: center;
		width: 24px;
		height: 24px;
		background: var(--ink);
		color: var(--white);
		font-size: 11px;
		font-weight: 600;
	}
	.me-text {
		min-width: 0;
	}
	.email {
		font-size: 12px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.role {
		font-size: 9px;
		color: var(--grey-2);
	}
	.warn {
		color: var(--danger);
		padding: 0 18px 8px;
	}
	.main {
		grid-column: 2;
		min-width: 0;
	}
	.rail-tip {
		position: fixed;
		z-index: 80;
		transform: translateY(-50%);
		padding: 5px 9px;
		background: var(--ink);
		color: var(--white);
		font-family: var(--font-body);
		font-size: 11px;
		font-weight: 500;
		letter-spacing: 0.04em;
		pointer-events: none;
		white-space: nowrap;
	}

	/* ── icon rail: manual collapse, or automatically at ≤ 1100px ── */
	.shell.collapsed {
		--col: var(--rail-w);
	}
	.shell.collapsed .side-head {
		flex-direction: column;
		justify-content: center;
		height: auto;
		padding: 12px 0;
		gap: 10px;
	}
	.shell.collapsed .logo,
	.shell.collapsed .item-label,
	.shell.collapsed .grp-btn,
	.shell.collapsed .me-text,
	.shell.collapsed .warn {
		display: none;
	}
	.shell.collapsed .grp-items {
		grid-template-rows: 1fr;
	}
	.shell.collapsed .grp-inner {
		padding: 6px 0;
	}
	.shell.collapsed .item {
		justify-content: center;
		padding: 0;
		height: 38px;
	}
	.shell.collapsed .badge.compact {
		position: absolute;
		top: 3px;
		right: 6px;
		min-width: 15px;
		height: 14px;
		padding: 0 3px;
		font-size: 9px;
	}
	.shell.collapsed .me-row {
		justify-content: center;
		padding: 0 0 8px;
	}
	@media (max-width: 1100px) and (min-width: 721px) {
		.shell {
			--col: var(--rail-w);
		}
		.side-head {
			flex-direction: column;
			justify-content: center;
			height: auto;
			padding: 12px 0;
			gap: 10px;
		}
		.logo,
		.item-label,
		.grp-btn,
		.me-text,
		.warn,
		.rail-btn {
			display: none;
		}
		.grp-items {
			grid-template-rows: 1fr;
		}
		.grp-inner {
			padding: 6px 0;
		}
		.item {
			justify-content: center;
			padding: 0;
			height: 38px;
		}
		.badge.compact {
			position: absolute;
			top: 3px;
			right: 6px;
			min-width: 15px;
			height: 14px;
			padding: 0 3px;
			font-size: 9px;
		}
		.me-row {
			justify-content: center;
			padding: 0 0 8px;
		}
	}

	/* ── mobile: top bar + drawer ── */
	@media (max-width: 720px) {
		.shell,
		.shell.collapsed {
			grid-template-columns: minmax(0, 1fr);
		}
		.main {
			grid-column: 1;
		}
		.topbar {
			position: sticky;
			top: 0;
			z-index: 40;
			display: flex;
			align-items: center;
			gap: 10px;
			height: 52px;
			padding: 0 8px;
			background: var(--white);
			border-bottom: 1px solid var(--grey-3);
		}
		.topbar .brand {
			flex: 1;
		}
		.top-todo {
			padding: 0 8px;
		}
		.scrim {
			display: block;
			position: fixed;
			inset: 0;
			z-index: 69;
			border: 0;
			background: rgb(10 10 10 / 0.4);
		}
		.side,
		.shell.collapsed .side {
			position: fixed;
			z-index: 70;
			inset: 0 auto 0 0;
			width: min(300px, 86vw);
			height: 100dvh;
			transform: translateX(-100%);
			visibility: hidden;
			transition:
				transform var(--dur-slow) var(--ease),
				visibility 0s linear var(--dur-slow);
		}
		.side.open {
			transform: none;
			visibility: visible;
			transition: transform var(--dur-slow) var(--ease);
		}
		.side-head .rail-btn {
			display: none;
		}
		.side-head .close-btn {
			display: inline-grid;
		}
		/* Drawer is always the full sidebar, even if the rail was chosen on desktop. */
		.shell.collapsed .side-head {
			flex-direction: row;
			justify-content: space-between;
			height: 56px;
			padding: 0 10px 0 18px;
		}
		.shell.collapsed .logo {
			display: inline;
		}
		.shell.collapsed .item-label,
		.shell.collapsed .me-text {
			display: block;
		}
		.shell.collapsed .grp-btn {
			display: flex;
		}
		.shell.collapsed .item {
			justify-content: flex-start;
			padding: 0 14px 0 18px;
			height: 40px;
		}
		.shell.collapsed .badge.compact {
			position: static;
		}
		.shell.collapsed .me-row {
			justify-content: flex-start;
			padding: 0 14px 8px 18px;
		}
		.item {
			height: 40px;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.side,
		.side.open,
		.grp-items,
		.chev {
			transition: none !important;
		}
	}
</style>
