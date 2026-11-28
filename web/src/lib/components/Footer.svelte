<script lang="ts">
	import type { PublicSettings } from '$lib/types';
	import Logo from './Logo.svelte';
	import Star from './Star.svelte';
	import Icon from './Icon.svelte';
	import NewsletterForm from './NewsletterForm.svelte';
	import PaymentMarks from './PaymentMarks.svelte';
	import CurrencySwitcher from './CurrencySwitcher.svelte';

	let { settings, currency, community = true }: { settings: PublicSettings; currency: string; community?: boolean } = $props();

	const cols = [
		{
			title: 'Shop',
			links: [
				['All Products', '/shop'],
				['Collections', '/collections'],
				['Fishing', '/collections/fishing'],
				['Sailing', '/collections/sailing'],
				['Gear', '/collections/gear']
			]
		},
		{
			title: 'Help',
			links: [
				['Contact', '/contact'],
				['FAQ', '/faq'],
				['Shipping', '/legal/shipping'],
				['Returns', '/legal/returns'],
				['My Account', '/account']
			]
		},
		{
			title: 'Company',
			links: [
				['About', '/about'],
				['Journal', '/journal'],
				['Commercial Accounts', '/operators'],
				['Affiliates', '/affiliates'],
				['Privacy Policy', '/legal/privacy'],
				['Terms & Conditions', '/legal/terms']
			]
		}
	] as const;

	const socials = $derived([
		{ name: 'instagram', label: 'Instagram', href: settings.socials.instagram },
		{ name: 'youtube', label: 'YouTube', href: settings.socials.youtube },
		{ name: 'facebook', label: 'Facebook', href: settings.socials.facebook },
		{ name: 'tiktok', label: 'TikTok', href: settings.socials.tiktok }
	] as const);

</script>

<footer class="ft" class:flush={!community}>
	<div class="wrap top" class:solo={!community}>
		{#if community}
		<section class="community" aria-labelledby="ft-community">
			<p class="label">Community</p>
			<h2 id="ft-community">Join The Crew</h2>
			<p class="lede">Field notes, first access to drops and 10% off your first order.</p>
			<NewsletterForm source="footer" />
		</section>
		{/if}

		<div class="cols">
			{#each cols as c (c.title)}
				<nav aria-label={c.title}>
					<h3 class="label">{c.title}</h3>
					<ul>
						{#each c.links as [label, href] (href)}<li><a {href}>{label}</a></li>{/each}
					</ul>
				</nav>
			{/each}
		</div>
	</div>

	<div class="wrap mid">
		<ul class="social" aria-label="Social">
			{#each socials as s (s.name)}
				<li>
					<a href={s.href} aria-label={s.label} rel="noopener me" target={s.href.startsWith('http') ? '_blank' : undefined}>
						<Icon name={s.name} size={22} />
					</a>
				</li>
			{/each}
		</ul>
		<PaymentMarks />
	</div>

	<div class="wrap bottom">
		<div class="mark"><Logo /></div>
		<div class="legal">
			<span class="star" aria-hidden="true"><Star /></span>
			<span>© {new Date().getFullYear()} Southstar</span>
			<span>ABN {settings.abn}</span>
			<nav class="legal-links" aria-label="Legal">
				<a href="/legal/terms">Terms &amp; Conditions</a>
				<a href="/legal/privacy">Privacy Policy</a>
				<a href="/legal/shipping">Shipping</a>
				<a href="/legal/returns">Returns</a>
			</nav>
			<span class="ft-cur"><CurrencySwitcher value={currency} id="cur-ft" placement="up" align="end" /></span>
		</div>
	</div>
</footer>

<style>
	.ft {
		border-top: var(--rule-ink);
		margin-top: clamp(64px, 10vw, 140px);
	}
	.top {
		display: grid;
		grid-template-columns: 1.2fr 2fr;
		gap: clamp(40px, 6vw, 120px);
		padding-block: clamp(48px, 6vw, 88px);
	}
	.community h2 {
		font-size: clamp(32px, 4vw, 56px);
		margin: 14px 0 12px;
	}
	.ft.flush {
		margin-top: 0;
		border-top: 0;
	}
	.top.solo {
		grid-template-columns: 1fr;
	}
	.star {
		color: var(--accent);
		font-size: 12px;
		margin-right: -12px;
	}
	.lede {
		color: var(--grey-2);
		max-width: 38ch;
		margin-bottom: 20px;
	}
	.cols {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 24px;
	}
	.cols h3 {
		font-weight: 400;
		margin-bottom: 18px;
	}
	.cols ul,
	.social {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.cols li {
		margin-bottom: 10px;
	}
	.cols a {
		font-size: 14px;
		transition: color var(--dur-fast) var(--ease);
	}
	.cols a:hover {
		color: var(--grey-2);
	}
	.mid {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 24px;
		flex-wrap: wrap;
		padding-block: 24px;
		border-top: var(--rule);
	}
	.social {
		display: flex;
		gap: 6px;
		margin-left: -9px;
	}
	.social a {
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		transition: color var(--dur-fast) var(--ease);
	}
	.social a:hover {
		color: var(--accent);
	}
	.bottom {
		padding-block: 24px 32px;
		border-top: var(--rule);
	}
	.mark {
		margin-bottom: clamp(20px, 3vw, 32px);
	}
	.mark :global(svg) {
		display: block;
		width: 100%;
		height: auto;
	}
	.legal {
		display: flex;
		gap: 24px;
		flex-wrap: wrap;
		align-items: center;
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
		font-size: 11px;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--grey-2);
	}
	.legal-links {
		display: flex;
		flex-wrap: wrap;
		gap: 6px 18px;
	}
	.legal-links a {
		transition: color var(--dur-fast) var(--ease);
	}
	.legal-links a:hover {
		color: var(--ink);
	}
	.ft-cur {
		margin-left: auto;
		color: var(--ink);
	}
	@media (max-width: 900px) {
		.ft-cur {
			margin-left: 0;
		}
		/* Trigger sits at the left on small screens: open the list rightwards. */
		.ft-cur :global(.list) {
			right: auto;
			left: 0;
		}
		.top {
			grid-template-columns: 1fr;
		}
	}
	@media (max-width: 520px) {
		.cols {
			grid-template-columns: 1fr 1fr;
		}
	}
</style>
