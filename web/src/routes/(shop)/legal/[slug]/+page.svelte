<script lang="ts">
	import Seo from '$lib/components/Seo.svelte';
	import PageHead from '$lib/components/PageHead.svelte';

	let { data } = $props();
</script>

<Seo title={data.page.seo.title || data.page.title} description={data.page.seo.description} />

<PageHead kicker="Help" title={data.page.title} />

<div class="wrap">
	<div class="prose body">{@html data.page.body_html}</div>
</div>

<style>
	.body {
		border-top: var(--rule-ink);
		padding-top: 32px;
	}
</style>
