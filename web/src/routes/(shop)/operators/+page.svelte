<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import SimpleForm from '$lib/components/SimpleForm.svelte';

	const perks = [
		['Contract Pricing', 'Pricing agreed for your business across the range, applied automatically when you sign in.'],
		['Bulk Ordering', 'Order a full crew in one grid — sizes across, quantities down. Reorder in one click.'],
		['Invoice Terms', 'Pay by card or on Net 14 / Net 30 invoice terms once approved.'],
		['Team Accounts', 'Add buyers and managers to one company account with shared order history.']
	];
</script>

<Seo title="Commercial Accounts" description="B2B contract pricing, bulk ordering and invoice terms for charter, tour and marine operators, and for retailers and stockists." image="/placeholders/placeholder3.jpg" />

<section class="hero">
	<img src="/placeholders/placeholder3.jpg" alt="Charter skipper on the water" width="3008" height="2008" fetchpriority="high" />
	<div class="wrap inner">
		<p class="label">Commercial</p>
		<h1>Kit Out<br />Your Crew</h1>
		<p>For retailers, charters, tours, fishing and marine operators.</p>
		<a class="btn light" href="#apply">Apply For An Account</a>
	</div>
</section>

<section class="wrap perks">
	{#each perks as [t, d], i (t)}
		<div>
			<span class="label">{String(i + 1).padStart(2, '0')}</span>
			<h2>{t}</h2>
			<p>{d}</p>
		</div>
	{/each}
</section>

<section class="wrap apply" id="apply" aria-labelledby="apply-title">
	<div>
		<h2 id="apply-title">Apply</h2>
		<p class="lede">We review applications within two business days. Approved accounts sign in through <a href="/account">My Account</a>.</p>
	</div>
	<SimpleForm
		endpoint="/api/operators/apply"
		submit="Submit Application"
		success="Application received. We’ll review and be in touch within two business days."
		fields={[
			{ name: 'business_name', label: 'Business Name', required: true, autocomplete: 'organization', half: true },
			{ name: 'abn', label: 'ABN', required: true, half: true },
			{ name: 'contact_name', label: 'Contact Name', required: true, autocomplete: 'name', half: true },
			{ name: 'email', label: 'Email', type: 'email', required: true, autocomplete: 'email', half: true },
			{ name: 'phone', label: 'Phone', type: 'tel', autocomplete: 'tel', half: true },
			{
				name: 'type',
				label: 'Business Type',
				type: 'select',
				required: true,
				half: true,
				options: [
					['charter', 'Fishing Charter'],
					['tour', 'Tour Operator'],
					['sailing', 'Sailing School / Club'],
					['marine', 'Marine Services'],
					['retailer', 'Retailer / Stockist'],
					['other', 'Other']
				]
			},
			{ name: 'crew_size', label: 'Crew / Team Size', half: true },
			{ name: 'website', label: 'Website', type: 'url', half: true },
			{ name: 'message', label: 'What Do You Need?', type: 'textarea' }
		]}
	/>
</section>

<style>
	.hero {
		position: relative;
		height: 72vh;
		min-height: 480px;
		color: var(--white);
		background: #1d3c55;
		overflow: hidden;
	}
	.hero img {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.hero::after {
		content: '';
		position: absolute;
		inset: 0;
		background: linear-gradient(0deg, rgb(10 10 10 / 0.6), transparent 60%);
	}
	.inner {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 56px;
		z-index: 1;
		display: grid;
		gap: 16px;
		justify-items: start;
	}
	.inner .label {
		color: rgb(255 255 255 / 0.8);
	}
	.inner h1 {
		font-size: clamp(44px, 8vw, 120px);
	}
	.perks {
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		gap: 24px;
		padding-block: clamp(48px, 7vw, 96px);
	}
	.perks div {
		border-top: var(--rule-ink);
		padding-top: 20px;
	}
	.perks h2 {
		font-size: 24px;
		margin: 14px 0 10px;
	}
	.perks p {
		color: var(--grey-2);
		font-size: 15px;
	}
	.apply {
		display: grid;
		grid-template-columns: 1fr 2fr;
		gap: clamp(32px, 6vw, 96px);
		padding-top: 40px;
		border-top: var(--rule-ink);
		scroll-margin-top: 80px;
	}
	.lede {
		color: var(--grey-2);
		margin-top: 12px;
	}
	.lede a {
		color: var(--ink);
		text-decoration: underline;
	}
	@media (max-width: 900px) {
		.perks {
			grid-template-columns: 1fr 1fr;
		}
		.apply {
			grid-template-columns: 1fr;
		}
	}
</style>
