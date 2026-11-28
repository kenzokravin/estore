<script lang="ts">
	import { page } from '$app/state';
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';
	import SimpleForm from '$lib/components/SimpleForm.svelte';
	import { SITE } from '$lib/site';

	const topic = page.url.searchParams.get('topic') ?? '';
</script>

<Seo title="Contact" description="Questions, orders, international enquiries — get in touch with Southstar." />

<PageHead kicker="Help" title="Contact" lede="We reply within one business day. Ordering from outside Australia? Choose International Order and we’ll sort shipping for you." />

<div class="wrap grid">
	<SimpleForm
		endpoint="/api/contact"
		submit="Send Message"
		success="Thanks — your message is in. We’ll reply within one business day."
		initial={{ topic }}
		fields={[
			{ name: 'name', label: 'Name', required: true, autocomplete: 'name', half: true },
			{ name: 'email', label: 'Email', type: 'email', required: true, autocomplete: 'email', half: true },
			{
				name: 'topic',
				label: 'Topic',
				type: 'select',
				required: true,
				options: [
					['order', 'Order Enquiry'],
					['international', 'International Order'],
					['returns', 'Returns'],
					['operators', 'Commercial Operators'],
					['affiliates', 'Affiliates'],
					['other', 'Something Else']
				]
			},
			{ name: 'message', label: 'Message', type: 'textarea', required: true }
		]}
	/>
	<aside class="side">
		<div>
			<p class="label">Email</p>
			<a href="mailto:{SITE.email}">{SITE.email}</a>
		</div>
		<div>
			<p class="label">Hours</p>
			<p>Mon–Fri, 9am–5pm AEST</p>
		</div>
		<div>
			<p class="label">Shipping</p>
			<p>Australia-wide. International by request.</p>
		</div>
	</aside>
</div>

<style>
	.grid {
		display: grid;
		grid-template-columns: 2fr 1fr;
		gap: clamp(32px, 6vw, 96px);
		border-top: var(--rule-ink);
		padding-top: 40px;
	}
	.side {
		display: grid;
		gap: 28px;
		align-content: start;
	}
	.side .label {
		margin-bottom: 6px;
	}
	.side a {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	@media (max-width: 800px) {
		.grid {
			grid-template-columns: 1fr;
		}
	}
</style>
