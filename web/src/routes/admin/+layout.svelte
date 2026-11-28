<script lang="ts">
	import '$lib/admin/admin.css';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import Logo from '$lib/components/Logo.svelte';
	import Star from '$lib/components/Star.svelte';
	import { adm } from '$lib/admin/api';
	import { NAV } from '$lib/admin/roles';

	let { data, children } = $props();

	const nav = $derived(
		NAV.map((g) => ({ ...g, items: g.items.filter((n) => data.me && n.roles.includes(data.me.role)) })).filter((g) => g.items.length)
	);

	const active = (href: string) => (href === '/admin' ? page.url.pathname === '/admin' : page.url.pathname.startsWith(href));

	async function logout() {
		await adm.post('/logout').catch(() => {});
		await goto('/admin', { invalidateAll: true });
	}
</script>

<svelte:head>
	<meta name="robots" content="noindex,nofollow" />
	<title>Admin | Southstar</title>
</svelte:head>

{#if data.me}
	<div class="shell">
		<aside class="side">
			<a class="brand" href="/admin" aria-label="Admin home"><Star /> <span class="logo"><Logo /></span></a>
			<nav aria-label="Admin">
				{#each nav as g (g.group)}
					{#if g.group}<p class="grp label">{g.group}</p>{/if}
					{#each g.items as n (n.href)}
						<a href={n.href} class:on={active(n.href)} aria-current={active(n.href) ? 'page' : undefined}>{n.label}</a>
					{/each}
				{/each}
			</nav>
			<div class="me">
				{#if data.me.totp_required}<p class="label warn">2FA setup required</p>{/if}
				<p class="label">{data.me.role}</p>
				<p class="email">{data.me.email}</p>
				<a class="label out" href="/admin/security">Security</a>
				<button class="label out" onclick={logout}>Sign Out</button>
			</div>
		</aside>
		<div class="main">
			{#if data.demo}<div class="a-banner">Demo mode — api unreachable, showing mock data. Changes will not save.</div>{/if}
			{@render children()}
		</div>
	</div>
{:else}
	{@render children()}
{/if}

<style>
	.shell {
		display: grid;
		grid-template-columns: 220px 1fr;
		min-height: 100vh;
	}
	.side {
		position: sticky;
		top: 0;
		height: 100vh;
		overflow-y: auto;
		display: flex;
		flex-direction: column;
		gap: 24px;
		padding: 20px 16px;
		border-right: 1px solid var(--grey-3);
		background: var(--white);
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 10px;
		color: var(--accent);
	}
	.logo {
		height: 11px;
		color: var(--ink);
	}
	nav {
		display: grid;
		gap: 2px;
		flex: 1;
		align-content: start;
	}
	.grp {
		margin: 14px 0 4px 10px;
		font-size: 10px;
	}
	nav a {
		padding: 6px 10px;
		font-size: 13px;
		border-left: 2px solid transparent;
		transition:
			background var(--dur-fast) var(--ease),
			border-color var(--dur-fast) var(--ease);
	}
	nav a:hover {
		background: var(--grey-1);
	}
	nav a.on {
		border-left-color: var(--accent);
		background: var(--grey-1);
		font-weight: 500;
	}
	.me p {
		margin: 0;
	}
	.email {
		font-size: 13px;
		word-break: break-all;
		margin: 4px 0 8px !important;
	}
	.warn {
		color: var(--danger);
	}
	.out {
		display: inline-block;
		margin-right: 12px;
		border: 0;
		background: none;
		padding: 0;
		cursor: pointer;
		text-decoration: underline;
	}
	.main {
		min-width: 0;
	}
	@media (max-width: 800px) {
		.shell {
			grid-template-columns: 1fr;
		}
		.side {
			position: static;
			height: auto;
		}
		nav {
			grid-auto-flow: column;
			overflow-x: auto;
		}
	}
</style>
