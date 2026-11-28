<script lang="ts">
	import type { PublicSettings } from '$lib/types';
	import Logo from './Logo.svelte';
	import Star from './Star.svelte';
	import Icon from './Icon.svelte';
	import NewsletterForm from './NewsletterForm.svelte';
	import CurrencySwitcher from './CurrencySwitcher.svelte';

	let { settings, currency }: { settings: PublicSettings; currency: string } = $props();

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
				['Commercial Operators', '/operators'],
				['Affiliates', '/affiliates'],
				['Privacy', '/legal/privacy'],
				['Terms', '/legal/terms']
			]
		}
	] as const;

	const socials = $derived([
		{ name: 'instagram', label: 'Instagram', href: settings.socials.instagram },
		{ name: 'youtube', label: 'YouTube', href: settings.socials.youtube },
		{ name: 'facebook', label: 'Facebook', href: settings.socials.facebook },
		{ name: 'tiktok', label: 'TikTok', href: settings.socials.tiktok }
	] as const);

	const pay = ['Visa', 'Mastercard', 'Amex', 'Apple Pay', 'Google Pay', 'Afterpay', 'Link'];
</script>

<footer class="ft">
	<div class="wrap top">
		<section class="community" aria-labelledby="ft-community">
			<p class="label"><Star /> Community</p>
			<h2 id="ft-community">Join The Crew</h2>
			<p class="lede">Field notes, first access to drops and 10% off your first order.</p>
			<NewsletterForm source="footer" />
		</section>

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
		<ul class="pay" aria-label="Payment methods">
			{#each pay as p (p)}<li>{p}</li>{/each}
		</ul>
	</div>

	<div class="wrap bottom">
		<div class="mark"><Logo /></div>
		<div class="legal">
			<span>© {new Date().getFullYear()} Southstar</span>
			<span>ABN {settings.abn}</span>
			<CurrencySwitcher value={currency} id="cur-ft" />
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
	.community .label :global(svg) {
		color: var(--accent);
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
	.social,
	.pay {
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
	.pay {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.pay li {
		font-family: var(--font-mono);
		font-size: 10px;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		padding: 5px 8px;
		border: var(--rule);
		color: var(--grey-2);
	}
	.bottom {
		padding-block: 24px 32px;
		border-top: var(--rule);
	}
	.mark {
		height: clamp(36px, 8.6vw, 132px);
		margin-bottom: 24px;
	}
	.mark :global(svg) {
		width: 100%;
		height: 100%;
	}
	.legal {
		display: flex;
		gap: 24px;
		flex-wrap: wrap;
		align-items: center;
		font-family: var(--font-mono);
		font-size: 11px;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--grey-2);
	}
	@media (max-width: 900px) {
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
