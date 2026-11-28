<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { adm } from '$lib/admin/api';
	import { load } from '$lib/admin/mock';
	import { fallback } from '$lib/fallback';
	import RichText from '$lib/admin/RichText.svelte';
	import SeoFields from '$lib/admin/SeoFields.svelte';

	let { data } = $props();

	type PageIn = { slug: string; title: string; body_html: string; body_json: unknown; seo: { title: string; description: string; og_image: string | null } };

	const slug = $derived(page.params.slug ?? '');
	let p = $state<PageIn | null>(null);
	let err = $state<string | null>(null);
	let saved = $state(false);

	$effect(() => {
		const s = slug;
		untrack(() => {
			load<PageIn>(`/pages/${s}`, data.demo)
				.then((r) => (p = r))
				.catch(() => {
					// demo: seed editor from storefront fallback copy
					const f = data.demo ? fallback.page(s) : null;
					if (f) p = { ...f, body_json: null, seo: { ...f.seo, og_image: null } };
					else err = 'Page not found.';
				});
		});
	});

	async function save() {
		if (!p) return;
		err = null;
		saved = false;
		try {
			await adm.put(`/pages/${slug}`, p);
			saved = true;
		} catch (x) {
			err = (x as Error).message;
		}
	}
</script>

<div class="a-page">
	<header class="a-head">
		<div><p class="label"><a href="/admin/pages">Pages</a> / {slug}</p><h1>{p?.title ?? slug}</h1></div>
		<div class="actions"><button class="btn a-btn" onclick={save} disabled={!p}>Save</button></div>
	</header>
	{#if err}<p class="notice err">{err}</p>{/if}
	{#if saved}<p class="notice ok">Saved</p>{/if}
	{#if p}
		<div class="a-grid">
			<section class="a-card">
				<label class="field"><span>Title</span><input bind:value={p.title} /></label>
				<div class="field"><span>Body</span><RichText bind:html={p.body_html} bind:json={p.body_json} /></div>
			</section>
			<SeoFields bind:seo={p.seo} fallbackTitle={p.title} />
		</div>
	{/if}
</div>
