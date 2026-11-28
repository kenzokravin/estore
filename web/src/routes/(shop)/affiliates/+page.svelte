<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import SimpleForm from '$lib/components/SimpleForm.svelte';

	const steps = [
		['01', 'Apply', 'Tell us about your channel and audience. We review every application.'],
		['02', 'Share', 'Get your own code and link. Your audience gets 10% off.'],
		['03', 'Earn', 'Earn 10% commission on every order, paid monthly.']
	];
</script>

<Seo title="Affiliates" description="Join the Southstar affiliate program. Your audience gets 10% off, you earn 10% commission." />

<PageHead kicker="Partners" title="Affiliate Program" lede="For anglers, sailors and creators who live by the water." />

<section class="wrap steps">
	{#each steps as [n, t, d] (n)}
		<div>
			<span class="label">{n}</span>
			<h2>{t}</h2>
			<p>{d}</p>
		</div>
	{/each}
</section>

<section class="wrap apply" aria-labelledby="apply">
	<div>
		<h2 id="apply">Apply</h2>
		<p class="lede">Already approved? <a href="/account">Sign in</a> to see your dashboard.</p>
		<p class="lede">Add at least one social profile or website. Handles like <span class="nb">@reefjack</span> or full profile links both work.</p>
	</div>
	<SimpleForm
		endpoint="/api/affiliates/apply"
		submit="Submit Application"
		success="Application received. We’ll be in touch within a few days."
		validate={(v) => (['instagram', 'tiktok', 'youtube', 'facebook', 'x', 'website'].some((k) => v[k]?.trim()) ? null : 'Add at least one social profile or website.')}
		fields={[
			{ name: 'name', label: 'Name', required: true, autocomplete: 'name', half: true },
			{ name: 'email', label: 'Email', type: 'email', required: true, autocomplete: 'email', half: true },
			{ name: 'instagram', label: 'Instagram', placeholder: '@handle', half: true },
			{ name: 'tiktok', label: 'TikTok', placeholder: '@handle', half: true },
			{ name: 'youtube', label: 'YouTube', placeholder: '@channel', half: true },
			{ name: 'facebook', label: 'Facebook', placeholder: 'Page name or link', half: true },
			{ name: 'x', label: 'X', placeholder: '@handle', half: true },
			{ name: 'website', label: 'Website / Blog', placeholder: 'yoursite.com.au', half: true },
			{ name: 'audience', label: 'Audience Size', half: true },
			{ name: 'code', label: 'Preferred Code', half: true },
			{ name: 'message', label: 'Why Southstar?', type: 'textarea' }
		]}
	/>
</section>

<style>
	.steps {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 24px;
		border-top: var(--rule-ink);
		padding-top: 32px;
	}
	.steps h2 {
		font-size: 32px;
		margin: 14px 0 10px;
	}
	.steps p {
		color: var(--grey-2);
	}
	.apply {
		display: grid;
		grid-template-columns: 1fr 2fr;
		gap: clamp(32px, 6vw, 96px);
		margin-top: clamp(56px, 8vw, 112px);
		padding-top: 40px;
		border-top: var(--rule-ink);
	}
	.lede {
		color: var(--grey-2);
		margin-top: 12px;
	}
	.nb {
		white-space: nowrap;
		color: var(--ink);
	}
	.lede a {
		color: var(--ink);
		text-decoration: underline;
	}
	@media (max-width: 800px) {
		.steps,
		.apply {
			grid-template-columns: 1fr;
		}
	}
</style>
