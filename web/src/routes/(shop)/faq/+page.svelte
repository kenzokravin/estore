<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';

	const faqs: [string, string][] = [
		['Where do you ship?', 'Australia-wide via Australia Post. International shipping is coming — contact us for international orders.'],
		['How much is shipping?', 'Standard is $9.95, free on orders over $150. Express is $14.95.'],
		['What is your returns policy?', 'Return unworn items with tags within 30 days. Start a return from your account.'],
		['Can I pay with Afterpay?', 'Yes. Afterpay, Apple Pay, Google Pay, Link and all major cards are accepted at checkout.'],
		['Can I use more than one discount code?', 'One code per order. Welcome, affiliate and promotional codes cannot be combined.'],
		['Do you offer bulk or crew pricing?', 'Yes — charter, tour and marine operators, and retailers or stockists, can apply for a commercial (B2B) account with contract pricing and invoice terms.'],
		['Why do I see prices in my currency?', 'We show prices in your local currency for convenience. Checkout is currently available to Australian addresses only.'],
		['How do I care for UPF fabrics?', 'Cold wash, line dry in the shade, no fabric softener. UPF protection lasts the life of the garment.']
	];

	const jsonld = [
		{
			'@context': 'https://schema.org',
			'@type': 'FAQPage',
			mainEntity: faqs.map(([q, a]) => ({ '@type': 'Question', name: q, acceptedAnswer: { '@type': 'Answer', text: a } }))
		}
	];
</script>

<Seo title="FAQ" description="Shipping, returns, payments and sizing — answers to common questions." {jsonld} />

<PageHead kicker="Help" title="FAQ" />

<div class="wrap list">
	{#each faqs as [q, a], i (i)}
		<details>
			<summary><span class="label">{String(i + 1).padStart(2, '0')}</span><span class="q">{q}</span></summary>
			<p>{a}</p>
		</details>
	{/each}
	<p class="more">Still stuck? <a href="/contact">Contact us</a>.</p>
</div>

<style>
	.list {
		max-width: 960px;
		margin-left: 0;
		border-top: var(--rule-ink);
	}
	details {
		border-bottom: var(--rule);
	}
	summary {
		list-style: none;
		display: grid;
		grid-template-columns: 48px 1fr 24px;
		align-items: baseline;
		gap: 12px;
		padding: 22px 0;
		cursor: pointer;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	summary::after {
		content: '+';
		font-family: var(--font-body);
		font-variant-numeric: tabular-nums;
	}
	details[open] summary::after {
		content: '−';
	}
	.q {
		font-family: var(--font-head);
		font-weight: 600;
		font-size: 20px;
		text-transform: uppercase;
		letter-spacing: -0.01em;
	}
	details p {
		padding: 0 0 22px 60px;
		margin: 0;
		color: #3a3a38;
		max-width: 64ch;
	}
	.more {
		padding-top: 32px;
		color: var(--grey-2);
	}
	.more a {
		color: var(--ink);
		text-decoration: underline;
	}
</style>
